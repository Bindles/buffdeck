use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::atomic::Ordering;

use crate::actions;
use crate::app::{AppView, OUTER_PAD};
use crate::config::{self, MAX_PROFILES, PROFILE_INPUT_IDS, THEMES};
use crate::notify::EventKind;
use crate::theme::{self, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{card, page_header};
use crate::widgets::*;

/// Label, enabled state, and short inline hint for the ALLOW MORE ACCOUNTS
/// control. `paid` is the plan gate; `more_on` is the saved opt-in.
fn more_accounts_control(_paid: bool, _more_on: bool) -> (&'static str, bool, &'static str) {
    // Hard safety cap: Freebuff allows one account per person. This control is
    // kept only so settings tests and old screens explain the cap clearly.
    (
        "HARD CAP · 1 CLI + 1 DESKTOP",
        false,
        "more accounts are never unlocked",
    )
}

impl AppView {
    pub fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let compact = f32::from(window.viewport_size().width) < 900.0;
        let cli_ok = config::cli_installed();
        let cli_path = config::cli_bin();
        let install_msg = self.cli_install_msg.lock().ok().and_then(|g| g.clone());
        let installing = self
            .cli_installing
            .load(std::sync::atomic::Ordering::Relaxed);
        self.ensure_catalog_refresh();
        let catalog = self.catalog_snapshot();
        let manifest_latest = catalog
            .as_ref()
            .and_then(|c| c.manifest.clone())
            .unwrap_or_else(crate::cli_release::default_manifest);
        let installed_ver = catalog.as_ref().and_then(|c| c.installed.clone());
        let manifest_err = catalog.as_ref().and_then(|c| c.manifest_err.clone());
        let catalog_ready = catalog.is_some();
        let update_avail = cli_ok
            && catalog_ready
            && installed_ver
                .as_deref()
                .is_none_or(|v| crate::cli_release::is_newer(v, &manifest_latest.version));
        let local_ip = config::local_ip().unwrap_or_else(|| "127.0.0.1".into());
        let share_url = format!("http://{}:{}/fleet", local_ip, self.settings.fleet_port);

        let mut scroll = div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .pb(px(22.));

        // ---------------------------------------------------------------- CLI engine
        let mut cli_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(key_value(
                "ENGINE",
                "official Freebuff CLI (native)",
                p.text,
            ))
            .child(key_value(
                "CLI BINARY",
                crate::stats::shorten_path(&cli_path.to_string_lossy()),
                if cli_ok { p.lime } else { p.rose },
            ))
            .child(key_value(
                "STATUS",
                if !cli_ok {
                    "missing".to_string()
                } else if !catalog_ready {
                    "installed · checking version…".to_string()
                } else {
                    crate::cli_release::version_text(installed_ver.as_deref(), &manifest_latest)
                },
                if !cli_ok {
                    p.rose
                } else if !catalog_ready {
                    p.muted
                } else if update_avail {
                    p.amber
                } else {
                    p.lime
                },
            ));
        for pr in &self.profiles {
            let slot = pr.slot;
            let accent = theme::accent_for_slot(slot);
            let on = self.settings.account_on(slot);
            let locked = self.settings.account_locked(slot);
            let logout_armed = self.account_logout_armed == Some(slot);
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .p(px(10.))
                .rounded(px(9.))
                .bg(if on { hx(p.bg_deep) } else { hxa(p.bg, 0.55) })
                .border_1()
                .border_color(if locked {
                    hxa(p.amber, 0.4)
                } else if on {
                    hx(p.border)
                } else {
                    hxa(p.border, 0.45)
                });
            let left = div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .when(compact, |el| el.w_full())
                .when(!compact, |el| el.flex_1())
                .child(dot(
                    if !on {
                        p.faint
                    } else if locked {
                        p.amber
                    } else if pr.logged_in {
                        accent
                    } else {
                        p.amber
                    },
                    false,
                ))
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
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(12.))
                                        .text_color(hx(if on { p.text } else { p.faint }))
                                        .child({
                                            let generic = format!("Account {}", slot + 1);
                                            if pr.name == generic {
                                                pr.name.clone()
                                            } else {
                                                format!("Account {} · {}", slot + 1, pr.name)
                                            }
                                        }),
                                )
                                .when(!on, |el| {
                                    el.child(pill("OFF · OPT-IN", p.muted, 0.08, p.border_hi))
                                })
                                .when(locked, |el| el.child(pill("LOCKED", p.amber, 0.1, p.amber)))
                                .child(if pr.logged_in {
                                    let c = if on { p.lime } else { p.muted };
                                    pill("LOGGED IN", c, 0.1, c)
                                } else if pr.held {
                                    pill("HELD · SIGNED OUT", p.muted, 0.1, p.muted)
                                } else {
                                    let c = if on { p.amber } else { p.muted };
                                    pill("NOT LOGGED IN", c, 0.1, c)
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(if on { p.muted } else { p.faint }))
                                .truncate()
                                .child(format!(
                                    "{} · {}",
                                    pr.config_dir.to_string_lossy(),
                                    pr.email.clone().unwrap_or_else(|| {
                                        if pr.held {
                                            "login held · USE to swap this slot in".into()
                                        } else {
                                            "no login yet".into()
                                        }
                                    })
                                )),
                        ),
                );
            let mut actions = div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .min_w_0()
                .when(compact, |el| el.w_full());
            if on {
                if pr.logged_in {
                    actions = actions.child(
                        button_base(format!("acct-hold-{}", slot), "HOLD", p.muted, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.hold_cli_slot(slot, cx);
                            })),
                    );
                } else {
                    let label = if pr.held { "USE" } else { "SIGN IN" };
                    actions = actions.child(
                        button_base(format!("acct-use-{}", slot), label, accent, true).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.use_cli_slot(slot, window, cx);
                            }),
                        ),
                    );
                }
                actions = actions.child(
                    button_base(
                        format!("acct-lock-{}", slot),
                        if locked { "UNLOCK" } else { "LOCK" },
                        if locked { p.amber } else { p.muted },
                        false,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_account_lock(slot, cx)),
                    ),
                );
                actions = actions.child(
                    button_base(format!("acct-off-{}", slot), "TURN OFF", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| this.set_account_on(slot, false, cx)),
                    ),
                );
            } else {
                actions = actions.child(
                    button_base(format!("acct-on-{}", slot), "TURN ON", p.cyan, true).on_click(
                        cx.listener(move |this, _, _, cx| this.set_account_on(slot, true, cx)),
                    ),
                );
            }
            if pr.logged_in || pr.held {
                actions = actions.child(
                    button_base(
                        format!("acct-logout-{}", slot),
                        if logout_armed {
                            "CONFIRM LOG OUT"
                        } else {
                            "LOG OUT"
                        },
                        p.rose,
                        logout_armed,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.account_logout_armed == Some(slot) {
                            this.logout_cli_slot(slot, cx);
                        } else {
                            this.account_logout_armed = Some(slot);
                            this.accounts_logout_all_armed = false;
                            this.toast(
                                "Click CONFIRM LOG OUT to delete this saved login.",
                                pal().amber,
                            );
                            cx.notify();
                        }
                    })),
                );
            }
            row = row.child(left).child(actions);
            cli_body = cli_body.child(row);
        }
        let limits = crate::account_limits::effective_limits(&self.settings);
        let paid = crate::account_limits::paid_plan_active();
        let more_on = self.settings.more_accounts && paid;
        let cli_signed = self.profiles.iter().filter(|pr| pr.logged_in).count();
        let held_any = self.profiles.iter().any(|pr| pr.held);
        let has_any_cli_login = cli_signed > 0 || held_any;
        let logout_all_armed = self.accounts_logout_all_armed;
        let desktop_signed = crate::account_limits::desktop_signed_in();
        let desktop_emails = crate::account_limits::desktop_signed_in_emails();
        let cli_color = if cli_signed < limits.cli {
            p.lime
        } else {
            p.amber
        };
        let desk_color = if desktop_signed < limits.desktop {
            p.lime
        } else {
            p.amber
        };
        let (more_label, _more_enabled, more_hint) = more_accounts_control(paid, more_on);
        let more_control: AnyElement = if paid {
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .when(compact, |el| el.w_full())
                .child(
                    button_base(
                        "more-accounts-toggle",
                        more_label,
                        if more_on { p.lime } else { p.cyan },
                        more_on,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_more_accounts(cx))),
                )
                .child(pill("PAID PLAN", p.lime, 0.1, p.lime))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .child(more_hint),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_1()
                .min_h(px(28.))
                .py(px(4.))
                .px(px(12.))
                .when(compact, |el| el.w_full())
                .rounded(px(7.))
                .border_1()
                .border_color(hxa(p.muted, 0.3))
                .bg(hxa(p.muted, 0.06))
                .opacity(0.55)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.))
                        .text_color(hx(p.muted))
                        .child(more_label),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.faint))
                        .child("PAID PLAN"),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(8.5))
                        .text_color(hx(p.amber))
                        .child(more_hint),
                )
                .into_any_element()
        };
        let limit_note = if paid {
            if more_on {
                format!(
                    "Hard cap on every plan: at most {} Freebuff CLI and {} Freebuff Desktop accounts signed in at once ({} total). Held CLI logins are restored, never auto-enabled.",
                    limits.cli,
                    limits.desktop,
                    limits.cli + limits.desktop
                )
            } else {
                format!(
                    "Paid plan detected, but the Freebuff hard cap is the same on every plan: at most {} Freebuff CLI and {} Freebuff Desktop accounts signed in at once ({} total). Extra CLI logins are held, never auto-enabled.",
                    limits.cli,
                    limits.desktop,
                    limits.cli + limits.desktop
                )
            }
        } else {
            format!(
                "Hard cap on every plan: at most {} Freebuff CLI and {} Freebuff Desktop accounts signed in at once. Extra CLI logins are signed out and held safe in ~/.config/buffdeck/held-accounts.",
                limits.cli, limits.desktop
            )
        };
        cli_body = cli_body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(10.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hxa(p.cyan, 0.25))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .child(section_label("LOGIN LIMITS", p.cyan))
                        .child(pill(
                            format!("{} CLI / {}", cli_signed.min(limits.cli), limits.cli),
                            cli_color,
                            0.1,
                            cli_color,
                        ))
                        .child(pill(
                            format!(
                                "{} DESKTOP / {}",
                                desktop_signed.min(limits.desktop),
                                limits.desktop
                            ),
                            desk_color,
                            0.1,
                            desk_color,
                        ))
                        .child(div().flex_1())
                        .child(more_control),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(limit_note),
                )
                .when(has_any_cli_login, |el| {
                    let mut row = div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .pt(px(2.))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.))
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("HOLD signs the slot out and keeps its login for later. LOG OUT deletes that saved login. LOG OUT ALL clears every CLI slot and held login."),
                        );
                    row = row.child(
                        button_base(
                            "accounts-logout-all",
                            if logout_all_armed {
                                "CONFIRM LOG OUT ALL"
                            } else {
                                "LOG OUT ALL"
                            },
                            p.rose,
                            logout_all_armed,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.accounts_logout_all_armed {
                                this.logout_all_cli(cx);
                            } else {
                                this.accounts_logout_all_armed = true;
                                this.account_logout_armed = None;
                                this.toast(
                                    "Click CONFIRM LOG OUT ALL to delete every CLI saved login.",
                                    pal().amber,
                                );
                                cx.notify();
                            }
                        })),
                    );
                    el.child(row)
                }),
        );
        cli_body = cli_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(format!(
                    "Any account slot 1–{} can hold a login, but at most {} Freebuff account is on at once; extra CLI logins stay held and off. USE or SIGN IN swaps a slot in and holds the lowest idle slot. LOCK keeps an account from starting or getting messages until you UNLOCK it. Each slot runs its own CLI process with its own FREEBUFF_CONFIG_DIR.",
                    MAX_PROFILES, config::MAX_ENABLED_ACCOUNTS
                )),
        );
        if desktop_signed > 0 {
            let over = desktop_signed > limits.desktop;
            let color = if over { p.amber } else { p.muted };
            let emails = if desktop_emails.is_empty() {
                "emails unavailable".to_string()
            } else {
                desktop_emails.join(", ")
            };
            let head = if over {
                format!(
                    "Freebuff Desktop has {} accounts signed in (limit {}): {}",
                    desktop_signed, limits.desktop, emails
                )
            } else {
                format!("Freebuff Desktop sign-ins ({}): {}", desktop_signed, emails)
            };
            cli_body = cli_body.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(10.))
                    .rounded(px(9.))
                    .when(over, |el| {
                        el.bg(hxa(p.amber, 0.08)).border_color(hxa(p.amber, 0.35))
                    })
                    .when(!over, |el| el.bg(hx(p.bg_deep)).border_color(hx(p.border)))
                    .border_1()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(color))
                            .whitespace_normal()
                            .child(head),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child("Sign out in Freebuff Desktop → Settings → Account. BuffDeck never changes desktop sign-in files."),
                    ),
            );
        }
        if let Some(msg) = install_msg {
            let color = if msg.starts_with("err:") {
                p.rose
            } else if msg.starts_with("ok:") {
                p.lime
            } else {
                p.cyan
            };
            cli_body = cli_body.child(
                div()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hxa(color, 0.08))
                    .border_1()
                    .border_color(hxa(color, 0.35))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(color))
                            .whitespace_normal()
                            .child(
                                msg.trim_start_matches("ok:")
                                    .trim_start_matches("err:")
                                    .trim()
                                    .to_string(),
                            ),
                    ),
            );
        }
        let install_btn = if installing {
            button_base("cli-install", "INSTALLING…", p.muted, false)
        } else {
            button_base(
                "cli-install",
                if cli_ok {
                    "REINSTALL / UPDATE CLI".to_string()
                } else {
                    format!("INSTALL FREEBUFF CLI v{}", manifest_latest.version)
                },
                if cli_ok { p.muted } else { p.cyan },
                !cli_ok,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.install_cli(cx);
            }))
        };
        cli_body = cli_body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(install_btn)
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .child("downloads from codebuff.com · sha256 checked"),
                ),
        );
        // CLI update, rollback, and daily check (item 23).
        let running_tabs = self.sessions.iter().filter(|s| s.is_some()).count().max(
            self.live
                .iter()
                .flatten()
                .filter(|l| l.session.alive())
                .count(),
        );
        let updating = self
            .settings_ui
            .update_busy
            .load(std::sync::atomic::Ordering::Relaxed);
        let prev_exists = crate::cli_release::prev_path(&cli_path).is_file();
        let upd_label = if updating {
            "UPDATING…".to_string()
        } else if update_avail {
            format!("UPDATE TO v{}", manifest_latest.version)
        } else {
            format!("REINSTALL v{}", manifest_latest.version)
        };
        let mut upd_row = div().flex().items_center().gap_2().w_full().flex_wrap();
        upd_row = upd_row
            .child(
                button_base(
                    "cli-update",
                    upd_label,
                    if update_avail { p.cyan } else { p.muted },
                    update_avail && !updating,
                )
                .on_click(cx.listener(|this, _, _, cx| this.start_cli_update(cx))),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .child(format!(
                        "manifest v{} · version checked {} · running tabs {}",
                        manifest_latest.version,
                        match catalog.as_ref().map(|c| c.at).unwrap_or(0) {
                            0 => "…".to_string(),
                            t => fmt_ago(t),
                        },
                        running_tabs
                    )),
            );
        if prev_exists {
            upd_row = upd_row.child(
                button_base("cli-rollback", "ROLL BACK", p.amber, false)
                    .on_click(cx.listener(|this, _, _, cx| this.cli_rollback(cx))),
            );
        }
        cli_body = cli_body.child(upd_row);
        if let Some(e) = manifest_err.clone() {
            cli_body = cli_body.child(msg_row(
                format!(
                    "Manifest error: {} (using the built-in v{})",
                    e, manifest_latest.version
                ),
                p.rose,
            ));
        }
        if self.settings_ui.stop_and_update && running_tabs > 0 {
            let refusal = crate::cli_release::update_refusal(running_tabs).unwrap_or("");
            cli_body = cli_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.))
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child(format!(
                                "{} Stop the tabs and update, or keep working.",
                                refusal
                            )),
                    )
                    .child(
                        button_base("cli-stop-update", "STOP TABS AND UPDATE", p.amber, true)
                            .on_click(cx.listener(|this, _, _, cx| this.stop_tabs_and_update(cx))),
                    ),
            );
        }
        let upd_msg = self
            .settings_ui
            .update_msg
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(m) = upd_msg {
            let color = if m.starts_with("err:") {
                p.rose
            } else if m.starts_with("ok:") {
                p.lime
            } else {
                p.cyan
            };
            cli_body = cli_body.child(msg_row(
                m.trim_start_matches("ok:")
                    .trim_start_matches("err:")
                    .trim()
                    .to_string(),
                color,
            ));
        }
        let auto_on = self.settings.cli_auto_check;
        let auto_btn = if auto_on {
            button_base("cli-auto-check", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.cli_auto_check = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("cli-auto-check", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.cli_auto_check = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        cli_body = cli_body.child(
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
                                .child("DAILY UPDATE CHECK"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Checks the release manifest in the background and shows a banner. It never installs without a click."),
                        ),
                )
                .child(auto_btn),
        );
        scroll = scroll.child(card(
            "CLI ENGINE & FREEBUFF ACCOUNT",
            &format!(
                "official Freebuff CLI · 1 CLI account on at a time · {} local slots",
                MAX_PROFILES
            ),
            p.cyan,
            cli_body.into_any_element(),
        ));
        scroll = scroll.child(self.render_providers_card(window, cx));

        // ---------------------------------------------------------------- Freebuff desktop app
        let desk = &self.desktop;
        let mut desk_body = div().flex().flex_col().gap_2().w_full();
        if desk.found {
            desk_body = desk_body
                .child(key_value(
                    "STATUS",
                    format!(
                        "found · {} project{} · {} chat{}",
                        desk.projects.len(),
                        if desk.projects.len() == 1 { "" } else { "s" },
                        desk.threads.len(),
                        if desk.threads.len() == 1 { "" } else { "s" }
                    ),
                    p.lime,
                ))
                .child(key_value(
                    "ACCOUNT",
                    if desk.email.is_empty() {
                        "not signed in".to_string()
                    } else {
                        desk.email.clone()
                    },
                    p.blue,
                ))
                .child(key_value(
                    "DATA FOLDER",
                    crate::stats::shorten_path(&desk.home),
                    p.text_soft,
                ));
            if let Some(s) = crate::desktop::fleet_snapshot(desk)
                && !s.active_title.is_empty()
            {
                desk_body = desk_body.child(key_value(
                    "LATEST THREAD",
                    format!("{} · {}", one_line(&s.active_title, 20), s.status_label()),
                    p.text_soft,
                ));
            }
            desk_body = desk_body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("BuffDeck reads the desktop app's project list and thread info from this folder. Its threads are merged into DECK, HISTORY, STATS and FLEET with a blue DESKTOP badge. New, working, finished or failed desktop threads also add a bell event and notification. Full chat text stays in the Freebuff desktop app; open its window only if you want it."),
            );
        } else {
            desk_body = desk_body
                .child(key_value("STATUS", "not found on this PC", p.muted))
                .child(key_value("DATA FOLDER", crate::stats::shorten_path(&desk.home), p.text_soft))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child("When the Freebuff desktop app runs on this PC, its projects and chats appear in DECK, HISTORY, STATS and FLEET automatically, marked DESKTOP."),
                );
        }
        scroll = scroll.child(card(
            "FREEBUFF DESKTOP APP",
            "one place for the desktop app and all CLI accounts",
            p.blue,
            desk_body.into_any_element(),
        ));

        // ---------------------------------------------------------------- Names
        let save_name = button_base("pc-save", "SAVE", p.cyan, false).on_click(cx.listener(
            |this, _, window, cx| {
                this.input_submit("machine", window, cx);
            },
        ));
        let mut names_body =
            div()
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .child(section_label("PC NAME ON THE FLEET PAGE", p.muted))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(div().flex_1().min_w(px(220.)).max_w(px(380.)).child(
                            self.input_box("machine", "e.g. Gaming PC, Office PC", window, cx),
                        ))
                        .child(save_name),
                )
                .child(div().h(px(4.)))
                .child(section_label("ACCOUNT LABELS", p.muted));
        for slot in 0..MAX_PROFILES {
            let id: &'static str = PROFILE_INPUT_IDS[slot];
            let pr = self.profiles[slot].clone();
            let accent = theme::accent_for_slot(slot);
            let save = button_base(("label-save", slot), "SAVE", accent, false).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.input_submit(PROFILE_INPUT_IDS[slot], window, cx);
                }),
            );
            names_body = names_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .w_full()
                    .p(px(9.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(dot(accent, false))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .w(px(160.))
                            .flex_none()
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.5))
                                    .text_color(hx(p.text))
                                    .child(format!("ACCOUNT {}", slot + 1)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(
                                        pr.email.clone().unwrap_or_else(|| "not logged in".into()),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(150.))
                            .max_w(px(280.))
                            .child(self.input_box(id, "Label shown in tabs & fleet", &*window, cx)),
                    )
                    .child(save),
            );
        }
        names_body = names_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.faint))
                .child(format!(
                    "host {} · machine id {}",
                    config::hostname(),
                    config::machine_id()
                )),
        );
        scroll = scroll.child(card(
            "NAMES",
            "how this PC and its accounts are labelled",
            p.violet,
            names_body.into_any_element(),
        ));

        // ---------------------------------------------------------------- Fleet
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
        scroll = scroll.child(card(
            "FLEET",
            "share this PC and watch your other PCs",
            p.lime,
            fleet_body.into_any_element(),
        ));

        // ---------------------------------------------------------------- Agent messages
        let msg_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Every agent terminal has a buffdeck-msg command on PATH. It types one prompt line into another account's terminal on this PC or on a LAN PC, and wakes an idle tab only when needed. Routing and delivery use small HTTP JSON calls, not a model turn."),
            )
            .child(section_label("COMMANDS", p.muted))
            .child(key_value("LIST TARGETS", "buffdeck-msg list", p.text))
            .child(key_value("ASK AND WAIT", "buffdeck-msg ask <target> \"task\" [--timeout N]", p.text))
            .child(key_value("SEND, REPLY LATER", "buffdeck-msg send <target[,target...]> \"task\"", p.text))
            .child(key_value(
                "ATTACH FILES",
                "buffdeck-msg ask|send ... --file <path> (up to 5, 25 MB each)",
                p.text,
            ))
            .child(key_value(
                "USE A TEMPLATE",
                "buffdeck-msg ask|send ... --template <name> key=value ...",
                p.text,
            ))
            .child(key_value("NAMED TEAMS", "buffdeck-msg team list|add|rm", p.text))
            .child(key_value("ANSWER A MESSAGE", "buffdeck-msg reply <id> \"answer\"", p.text))
            .child(key_value("RETRY A DROPPED MESSAGE", "buffdeck-msg retry <id>", p.text))
            .child(key_value("STOP WAITING", "buffdeck-msg cancel <id>", p.text))
            .child(key_value("TRY A QUEUED MESSAGE AGAIN", "buffdeck-msg send-now <id>", p.text))
            .child(key_value("SHOW A PAIRING CODE", "buffdeck-msg pair-show", p.text))
            .child(key_value("PAIR WITH A PC", "buffdeck-msg pair <pc> <code>", p.text))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("`buffdeck-msg list` also shows messages waiting for a reply, dropped messages with the reason, and recent answers. The FLEET page shows the same lists with CANCEL and RETRY buttons. The message log is saved in messages.json."),
            )
            .child(section_label("TARGETS", p.muted))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("a1…a4 · account name on this PC · PC-NAME/a2 · PC-NAME · project folder name (finds the live tab on any online PC)"),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Other PCs need SHARE ON LAN on both sides and must be paired once in the FLEET card. The turn's answer is sent back when the turn ends, also for a busy tab (each steered message gets its own part). Helper path: <buffdeck_home>/bin/buffdeck-msg"),
            )
            .child(section_label("PAIRING AND SIGNED MESSAGES", p.muted))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Pair each PC once in the FLEET card above: PAIR PC shows a 6-digit code here; enter this PC's name and the code on the other PC (or run buffdeck-msg pair-show here and buffdeck-msg pair <pc> <code> there). Every /msg and /msg-reply between paired PCs is signed with HMAC-SHA256 over method, path, timestamp, and nonce. Missing or wrong signatures, stale timestamps (over 60 s off), and reused nonces get HTTP 403. Keys live in peers.json (mode 0600), never in settings.json or logs. An unpaired PC cannot send messages; /fleet stays readable for discovery. Attached files go to <buffdeck_home>/inbox/<message-id>/ (mode 0600, removed after 7 days) and travel over signed /msg-file. Peer trust: STATUS is status only; MESSAGES is passive only (mail and bus); AGENT allows chat prompts, mail and the bus; CONTROL adds signed /ctl-action requests, and approval is on by default. Pairing and unpairing need a person in the app or with buffdeck-msg; agents cannot pair or unpair over the control port."),
            );
        scroll = scroll.child(card(
            "AGENT MESSAGES",
            "agent to agent across accounts and PCs",
            p.cyan,
            msg_body.into_any_element(),
        ));

        // ---------------------------------------------------------------- Notifications
        let switch_rows = [
            (
                "notify-reply",
                "REPLIES",
                "a reply to a message sent from this PC",
                EventKind::Reply,
                self.settings.notify_reply,
            ),
            (
                "notify-dropped",
                "DROPPED MESSAGES",
                "a waiting message was dropped, with the reason",
                EventKind::Dropped,
                self.settings.notify_dropped,
            ),
            (
                "notify-turn",
                "TURN ENDED",
                "an account finished a turn while the window is not focused",
                EventKind::TurnEnded,
                self.settings.notify_turn,
            ),
            (
                "notify-peer",
                "PEER OFFLINE",
                "a saved PC stopped answering",
                EventKind::PeerOffline,
                self.settings.notify_peer,
            ),
            (
                "notify-desktop",
                "DESKTOP ACTIVITY",
                "a Freebuff Desktop thread is new, starts working, or finishes",
                EventKind::Desktop,
                self.settings.notify_desktop,
            ),
            (
                "notify-autonomy",
                "AUTONOMY",
                "autonomy stops on a cap or a task reaches NEEDS YOU",
                EventKind::Autonomy,
                self.settings.notify_autonomy,
            ),
        ];
        let mut notify_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("The bell in the top bar always keeps the last 50 events; click an entry to open it. Desktop notifications fire only while the BuffDeck window is not focused. A start does not replay old messages."),
            );
        for (id, title, desc, kind, on) in switch_rows {
            let btn = if on {
                button_base(id, "ON", p.lime, true).on_click(cx.listener(move |this, _, _, cx| {
                    this.set_notify_pref(kind, false, cx);
                }))
            } else {
                button_base(id, "OFF", p.muted, false).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.set_notify_pref(kind, true, cx);
                    },
                ))
            };
            notify_body = notify_body.child(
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
                                    .child(title),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .child(desc),
                            ),
                    )
                    .child(btn),
            );
        }
        scroll = scroll.child(card(
            "NOTIFICATIONS",
            "desktop alerts and the bell list",
            p.violet,
            notify_body.into_any_element(),
        ));
        // ---------------------------------------------------------------- Themes
        let mut theme_row = div().flex().gap_3().w_full().flex_wrap();
        for (id, label) in THEMES {
            let pal_t = match id {
                "midnight" => theme::MIDNIGHT,
                "daylight" => theme::DAYLIGHT,
                _ => theme::NEON,
            };
            let active = self.settings.theme == id;
            let id_s = id.to_string();
            let tile = div()
                .id(format!("theme-{}", id))
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_w(px(190.))
                .p(px(12.))
                .rounded(px(11.))
                .cursor_pointer()
                .bg(hx(pal_t.bg))
                .border_1()
                .border_color(if active { hx(pal_t.cyan) } else { hx(p.border) })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.apply_theme(&id_s, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.5))
                                .text_color(hx(pal_t.text))
                                .child(label.to_string()),
                        )
                        .when(active, |el| {
                            el.child(pill("ACTIVE", pal_t.cyan, 0.16, pal_t.cyan))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .p(px(8.))
                        .rounded(px(8.))
                        .bg(hx(pal_t.panel))
                        .border_1()
                        .border_color(hx(pal_t.border))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .w(px(26.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.cyan)),
                                )
                                .child(
                                    div()
                                        .w(px(16.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.violet)),
                                )
                                .child(
                                    div()
                                        .w(px(12.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.lime)),
                                )
                                .child(
                                    div()
                                        .w(px(10.))
                                        .h(px(5.))
                                        .rounded(px(999.))
                                        .bg(hx(pal_t.pink)),
                                ),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.))
                                .text_color(hx(pal_t.text_soft))
                                .child("$ freebuff  ·  BuffDeck deck"),
                        ),
                );
            theme_row = theme_row.child(tile);
        }
        let mut appearance_body = div().flex().flex_col().gap_3().w_full().child(theme_row);
        let cur_scale = self.settings.ui_scale;
        let mut scale_row = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .flex_wrap()
            .child(section_label("UI SCALE", p.muted));
        for s in crate::scale::UiScale::all() {
            let s = *s;
            let active = s == cur_scale;
            scale_row = scale_row.child(
                div()
                    .id(format!("scale-{}", s.percent()))
                    .h(px(crate::scale::hit_height(26.)))
                    .px(px(12.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.cyan, 0.16)).border_color(hxa(p.cyan, 0.65))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep))
                            .border_color(hx(p.border))
                            .hover(|st| st.border_color(hxa(p.cyan, 0.45)))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.ui_scale = s;
                        crate::scale::set_current(s);
                        this.save_settings();
                        this.toast(format!("UI scale: {}%", s.percent()), pal().cyan);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(if active { p.cyan } else { p.muted }))
                            .child(format!("{}%", s.percent())),
                    ),
            );
        }
        appearance_body = appearance_body.child(scale_row);
        let reduce = self.settings.reduce_motion;
        let reduce_btn = if reduce {
            button_base("reduce-motion", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.reduce_motion = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("reduce-motion", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.reduce_motion = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        appearance_body = appearance_body.child(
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
                                .child("REDUCE MOTION"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .child("Freezes the sample motion dot below. BuffDeck has no other live animations yet."),
                        ),
                )
                .child(reduce_btn),
        );
        // Live preview tile: shows the chosen scale and motion setting.
        let alpha = crate::scale::pulse_alpha(now_ms(), reduce);
        appearance_body = appearance_body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .p(px(crate::scale::scale(10.0, cur_scale)))
                .rounded(px(10.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(hx(p.border))
                .child(dot(p.lime, !reduce && alpha > 0.4))
                .child(
                    div()
                        .w(px(crate::scale::scale(120.0, cur_scale)))
                        .h(px(crate::scale::hit_height(8.0)))
                        .rounded(px(999.))
                        .bg(hxa(p.cyan, 0.3))
                        .child(
                            div()
                                .w(px(crate::scale::scale(72.0, cur_scale)))
                                .h_full()
                                .rounded(px(999.))
                                .bg(hx(p.cyan)),
                        ),
                )
                .child(pill(
                    format!("{}% · sample", cur_scale.percent()),
                    p.cyan,
                    0.1,
                    p.cyan,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(crate::scale::font(10.0, cur_scale)))
                        .text_color(hx(p.text_soft))
                        .child("Preview text"),
                ),
        );
        scroll = scroll.child(card(
            "APPEARANCE",
            "themes, UI scale, and comfort",
            p.cyan,
            appearance_body.into_any_element(),
        ));

        // ---------------------------------------------------------------- Prompt queue
        let q_on = self.settings.queue_enabled;
        let q_waiting: usize = self.prompt_queues.iter().map(|q| q.items.len()).sum();
        let q_toggle = if q_on {
            button_base("queue-setting-toggle", "ON", p.lime, true)
                .on_click(cx.listener(|this, _, _, cx| this.queue_enable(false, cx)))
        } else {
            button_base("queue-setting-toggle", "OFF", p.muted, false)
                .on_click(cx.listener(|this, _, _, cx| this.queue_enable(true, cx)))
        };
        let q_open = button_base("queue-setting-open", "OPEN QUEUE PANEL", p.amber, false)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_queue_panel();
                this.nav = crate::app::Nav::Deck;
                this.save_settings();
                cx.notify();
            }));
        let mut queue_body = div()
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
                                    .child("PROMPT QUEUE (OPT-IN)"),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .whitespace_normal()
                                    .child("Off: normal terminal typing, unchanged. On: prompts wait in an editable queue; one is sent only after the current turn ends."),
                            ),
                    )
                    .child(q_toggle),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(pill(
                        if q_on { "QUEUE ON" } else { "QUEUE OFF" },
                        if q_on { p.lime } else { p.muted },
                        0.1,
                        if q_on { p.lime } else { p.muted },
                    ))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(format!("{} queued prompt{}", q_waiting, if q_waiting == 1 { "" } else { "s" })),
                    )
                    .child(div().flex_1())
                    .child(q_open),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Direct typing sends text at once; while a turn runs, the CLI can fold it into that turn as steering. Queue mode keeps each prompt separate and sends it as the next turn. This is a control and ordering choice, not a proven token saving, so it stays opt-in. Local FIX SPELLING and UNDO use no API or model."),
            );
        queue_body = queue_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.faint))
                .whitespace_normal()
                .child("Queue panel: edit, reorder, delete, hold/resume, fix spelling, undo. Up to 20 prompts per chat tab; saved in prompt_queue.json. Cleared, deleted, or closed-tab prompts stay in RECENTLY REMOVED so they can be restored."),
        );
        scroll = scroll.child(card(
            "PROMPT QUEUE",
            "held prompts · edit · reorder · local spell fix + free undo",
            p.amber,
            queue_body.into_any_element(),
        ));
        let adv_label = if self.settings_advanced {
            "HIDE ADVANCED"
        } else {
            "SHOW ADVANCED"
        };
        scroll = scroll.child(card(
            "ADVANCED",
            "templates, budgets, rules, backup, checkup and shortcuts",
            p.muted,
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(150.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(if self.settings_advanced {
                            "Advanced cards are shown below."
                        } else {
                            "Hidden to keep CONFIG simple. Open this only when you need templates, budgets, rules, backup, checkup or shortcuts."
                        }),
                )
                .child(
                    button_base("settings-advanced-toggle", adv_label, p.cyan, false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_advanced = !this.settings_advanced;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        ));
        if self.settings_advanced {
            scroll = scroll.child(self.templates_card(window, cx));
            scroll = scroll.child(self.budgets_card(window, cx));
            scroll = scroll.child(self.rules_card(window, cx));
            scroll = scroll.child(self.backup_card(window, cx));
            scroll = scroll.child(self.checkup_card(window, cx));
        }

        // ---------------------------------------------------------------- About
        let copy_diag = button_base("copy-diagnostics", "COPY DIAGNOSTICS", p.cyan, false)
            .on_click(cx.listener(|this, _, _, cx| {
                let rows = crate::checks::run_checks();
                let text = crate::checks::diagnostics_text(&rows);
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                this.toast(
                    "Diagnostics copied to clipboard (no keys or tokens)",
                    pal().lime,
                );
            }));
        let mut about_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(key_value(
                "BUFFDECK VERSION",
                format!("v{}", config::VERSION),
                p.text,
            ))
            .child(key_value(
                "CONFIG HOME",
                config::buffdeck_home().to_string_lossy().to_string(),
                p.text_soft,
            ))
            .child(key_value(
                "LOG FILE",
                crate::log::log_path().to_string_lossy().to_string(),
                p.text_soft,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(copy_diag)
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .child(
                                "buffdeck --doctor prints the same health checks in a terminal.",
                            ),
                    ),
            );
        if self.settings_advanced {
            about_body = about_body.child(section_label("SHORTCUTS", p.muted));
            let capture = self.shortcut_capture.clone();
            let override_count = crate::keymap::override_count();
            if let Some(cap_id) = capture.as_deref() {
                let title = actions::actions()
                    .iter()
                    .find(|a| a.id == cap_id)
                    .map(|a| a.title)
                    .unwrap_or("this action");
                about_body = about_body.child(
                    div()
                        .w_full()
                        .px(px(8.))
                        .py(px(5.))
                        .rounded(px(7.))
                        .bg(hxa(p.amber, 0.12))
                        .border_1()
                        .border_color(hxa(p.amber, 0.4))
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("Press a new key for {}… Esc cancels.", title)),
                );
            }
            for a in actions::actions() {
                let Some(key) = actions::effective_key(a) else {
                    continue;
                };
                let id: &'static str = a.id;
                let is_over = crate::keymap::has_override(id);
                let capturing = capture.as_deref() == Some(id);
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.text_soft))
                            .truncate()
                            .child(a.title),
                    )
                    .child(pill(actions::pretty_key(&key), p.cyan, 0.10, p.cyan))
                    .child(
                        button_base(
                            format!("shortcut-remap-{}", id),
                            if capturing { "PRESS KEY…" } else { "REMAP" },
                            if capturing { p.amber } else { p.cyan },
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.shortcut_remap_start(id, cx);
                        })),
                    );
                if is_over {
                    row = row.child(
                        button_base(format!("shortcut-clear-{}", id), "RESET", p.muted, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.shortcut_clear(id, cx);
                            })),
                    );
                }
                about_body = about_body.child(row);
            }
            let mut foot = div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .w_full()
                .pt(px(2.))
                .child(hint_line(
                    "Click REMAP, then press a new key with Ctrl or Alt (or F1–F12). Conflicts are refused. Esc cancels. Saved in keymap.json.",
                ));
            if override_count > 0 {
                foot = foot.child(
                    button_base("shortcut-reset-all", "RESET ALL", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.shortcut_reset_all(cx))),
                );
            }
            about_body = about_body.child(foot);
        }
        about_body = about_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child("Click a terminal to type · right-click pastes · Ctrl+Shift+V pastes to the terminal · Esc leaves an input box · F1 or Ctrl+K work from any screen. Use the pencil in the right sidebar to edit panels."),
        );
        scroll = scroll.child(card(
            "ABOUT & SHORTCUTS",
            "paths and quick help",
            p.muted,
            about_body.into_any_element(),
        ));

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .px(px(OUTER_PAD + 4.))
            .pt(px(14.))
            .child(page_header(
                "CONFIG",
                "engine, desktop app, names, fleet, themes",
                p.lime,
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon(IconName::Settings, p.muted, 14.))
                        .child(
                            button_base(
                                "settings-advanced-top",
                                if self.settings_advanced {
                                    "HIDE ADVANCED"
                                } else {
                                    "ADVANCED"
                                },
                                p.cyan,
                                false,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_advanced = !this.settings_advanced;
                                cx.notify();
                            })),
                        )
                        .child(pill("ENTER OR SAVE TO APPLY", p.muted, 0.08, p.border_hi))
                        .into_any_element(),
                ),
            ))
            .child(scroll)
            .into_any_element()
    }
}

/// Background health-check and CLI-version snapshot for CONFIG.
#[derive(Clone, Debug, Default)]
struct Catalog {
    installed: Option<String>,
    manifest: Option<crate::cli_release::CliRelease>,
    manifest_err: Option<String>,
    rows: Vec<crate::checks::CheckRow>,
    at: i64,
}

/// CONFIG card state (templates, budgets, rules, CLI update, backup, checkup, comfort).
#[derive(Default)]
pub struct SettingsUi {
    catalog: std::sync::Arc<std::sync::Mutex<Option<Catalog>>>,
    catalog_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    catalog_started: i64,
    catalog_seen: i64,
    update_msg: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    update_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    update_busy_seen: bool,
    update_seen: Option<String>,
    update_notice: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    notice_seen: Option<String>,
    stop_and_update: bool,
    auto_check_at: i64,
    tpl_sel: Option<String>,
    tpl_msg: Option<(String, bool)>,
    budget_tracker: crate::budgets::BudgetTracker,
    budget_msg: Option<(String, bool)>,
    budget_synced: bool,
    rules_cache: Vec<crate::rules::Rule>,
    rules_at: i64,
    rule_trigger: u8,
    rule_slot: usize,
    rule_action: u8,
    rule_msg: Option<(String, bool)>,
    prev_working: [bool; MAX_PROFILES],
    prev_live: [bool; MAX_PROFILES],
    prev_init: bool,
    last_rules_tick: i64,
    last_rule_refusal_ms: i64,
    last_budget_tick: i64,
    backup_include_log: bool,
    backup_include_key: bool,
    backup_msg: Option<(String, bool)>,
    import_preview: Option<(String, Vec<String>)>,
    reset_msg: Option<(String, bool)>,
}

/// One colored message line used by the CONFIG cards.
pub(crate) fn msg_row(text: String, color: u32) -> Div {
    div()
        .w_full()
        .p(px(9.))
        .rounded(px(8.))
        .bg(hxa(color, 0.08))
        .border_1()
        .border_color(hxa(color, 0.35))
        .child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(color))
                .whitespace_normal()
                .child(text),
        )
}

/// Download, verify, unpack, and swap the CLI binary for `manifest` (item 23).
fn do_cli_update(manifest: &crate::cli_release::CliRelease) -> String {
    let cli_bin = config::cli_bin();
    let dir = cli_bin
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(config::default_cli_dir);
    let tmp = std::env::temp_dir().join(format!("buffdeck-cli-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    if let Err(e) = std::fs::create_dir_all(&tmp) {
        return format!("err: cannot create temp folder: {}", e);
    }
    let tgz = tmp.join("cli.tgz");
    let res = (|| -> Result<String, String> {
        let out = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "240", "-o"])
            .arg(&tgz)
            .arg(&manifest.url)
            .output()
            .map_err(|e| format!("could not run curl: {}", e))?;
        if !out.status.success() {
            return Err(format!(
                "download failed: {}",
                one_line(&String::from_utf8_lossy(&out.stderr), 160)
            ));
        }
        crate::cli_release::verify_file(&tgz, &manifest.sha256)?;
        let unpack = |flag: &str| {
            std::process::Command::new("tar")
                .arg(flag)
                .arg(&tgz)
                .arg("-C")
                .arg(&tmp)
                .output()
        };
        let ok = unpack("-xzf").map(|o| o.status.success()).unwrap_or(false)
            || unpack("-xJf").map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            return Err("could not unpack the CLI archive".into());
        }
        let new_bin = tmp.join("freebuff");
        if !new_bin.is_file() {
            return Err("the archive does not contain freebuff".into());
        }
        let _ = std::fs::create_dir_all(&dir);
        let wasm = tmp.join("tree-sitter.wasm");
        if wasm.is_file() {
            let _ = std::fs::copy(&wasm, dir.join("tree-sitter.wasm"));
        }
        crate::cli_release::swap_with_prev(&new_bin, &cli_bin)?;
        crate::platform::make_executable(&cli_bin);
        let _ = std::fs::remove_file(config::buffdeck_home().join("cli_version.json"));
        Ok(format!(
            "ok: Freebuff CLI v{} installed; the old binary is kept as freebuff.prev.",
            manifest.version
        ))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    match res {
        Ok(m) => m,
        Err(e) => format!("err: CLI update failed: {}", e),
    }
}

/// One background check for the optional daily CLI update banner.
fn do_cli_auto_check() -> Option<String> {
    let manifest = crate::cli_release::load_manifest().ok()?;
    let home = config::buffdeck_home();
    let cli = config::cli_bin();
    let installed = crate::cli_release::cached_version(
        &home.join("cli_version.json"),
        &cli,
        crate::cli_release::VERSION_CACHE_TTL_MS,
        now_ms(),
    );
    if installed
        .as_deref()
        .is_none_or(|v| crate::cli_release::is_newer(v, &manifest.version))
    {
        Some(format!(
            "CLI update available: v{} (installed {})",
            manifest.version,
            installed.unwrap_or_else(|| "unknown".into())
        ))
    } else {
        None
    }
}

impl AppView {
    fn catalog_snapshot(&self) -> Option<Catalog> {
        self.settings_ui.catalog.lock().ok().and_then(|g| g.clone())
    }

    /// Timestamp of the cached catalog without cloning its rows (tick path).
    fn catalog_at(&self) -> i64 {
        self.settings_ui
            .catalog
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.at))
            .unwrap_or(0)
    }

    /// Start one background refresh of the CLI version, release manifest, and
    /// health checks when the cached snapshot is missing or older than 15 s.
    fn ensure_catalog_refresh(&mut self) {
        let now = now_ms();
        let stale = match self.catalog_snapshot() {
            Some(c) => now - c.at > 15_000,
            None => true,
        };
        if !stale || self.settings_ui.catalog_busy.load(Ordering::Relaxed) {
            return;
        }
        if self.settings_ui.catalog_started > 0 && now - self.settings_ui.catalog_started < 1500 {
            return;
        }
        self.settings_ui.catalog_started = now;
        self.settings_ui.catalog_busy.store(true, Ordering::Relaxed);
        let slot = self.settings_ui.catalog.clone();
        let busy = self.settings_ui.catalog_busy.clone();
        let home = config::buffdeck_home();
        let cli = config::cli_bin();
        std::thread::spawn(move || {
            let manifest = crate::cli_release::load_manifest();
            let manifest_err = manifest.as_ref().err().cloned();
            let manifest = manifest.ok();
            let installed = crate::cli_release::cached_version(
                &home.join("cli_version.json"),
                &cli,
                crate::cli_release::VERSION_CACHE_TTL_MS,
                now_ms(),
            );
            let rows = crate::checks::run_checks();
            if let Ok(mut g) = slot.lock() {
                *g = Some(Catalog {
                    installed,
                    manifest,
                    manifest_err,
                    rows,
                    at: now_ms(),
                });
            }
            busy.store(false, Ordering::Relaxed);
        });
    }

    /// Start the CLI update flow (item 23). Refuses while tabs run.
    fn start_cli_update(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.update_busy.load(Ordering::Relaxed) {
            return;
        }
        let running = self.sessions.iter().filter(|s| s.is_some()).count().max(
            self.live
                .iter()
                .flatten()
                .filter(|l| l.session.alive())
                .count(),
        );
        if let Some(refusal) = crate::cli_release::update_refusal(running) {
            self.settings_ui.stop_and_update = true;
            self.toast(
                format!(
                    "{} ({} tab{} running)",
                    refusal,
                    running,
                    if running == 1 { "" } else { "s" }
                ),
                pal().amber,
            );
            cx.notify();
            return;
        }
        self.settings_ui.stop_and_update = false;
        let manifest = match crate::cli_release::load_manifest() {
            Ok(m) => m,
            Err(e) => {
                self.toast(format!("CLI update: {}", e), pal().rose);
                cx.notify();
                return;
            }
        };
        self.settings_ui.update_busy.store(true, Ordering::Relaxed);
        self.settings_ui.update_seen = Some("Downloading and checking the CLI update…".into());
        if let Ok(mut g) = self.settings_ui.update_msg.lock() {
            *g = Some("Downloading and checking the CLI update…".into());
        }
        let msg = self.settings_ui.update_msg.clone();
        let busy = self.settings_ui.update_busy.clone();
        std::thread::spawn(move || {
            let text = do_cli_update(&manifest);
            if let Ok(mut g) = msg.lock() {
                *g = Some(text);
            }
            busy.store(false, Ordering::Relaxed);
        });
        cx.notify();
    }

    fn stop_tabs_and_update(&mut self, cx: &mut Context<Self>) {
        self.close_all_chats_keep_queues(cx);
        self.start_cli_update(cx);
    }

    fn cli_rollback(&mut self, cx: &mut Context<Self>) {
        let cli_bin = config::cli_bin();
        match crate::cli_release::rollback(&cli_bin) {
            Ok(()) => {
                let _ = std::fs::remove_file(config::buffdeck_home().join("cli_version.json"));
                self.toast("Rolled back to the previous CLI binary.", pal().lime);
            }
            Err(e) => self.toast(format!("Rollback: {}", e), pal().rose),
        }
        cx.notify();
    }

    /// CHECKUP card (item 13): rows from the shared `checks` module, with FIX buttons.
    fn checkup_card(&mut self, _window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let catalog = self.catalog_snapshot();
        let rows = catalog.as_ref().map(|c| c.rows.clone()).unwrap_or_default();
        let at = catalog.as_ref().map(|c| c.at).unwrap_or(0);
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("The same health checks as `buffdeck --doctor`. FAIL rows offer a FIX button. COPY DIAGNOSTICS copies the text with keys and tokens removed."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        button_base("checkup-refresh", "REFRESH", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings_ui.catalog_started = 0;
                                if let Ok(mut g) = this.settings_ui.catalog.lock() {
                                    *g = None;
                                }
                                this.settings_ui.catalog_seen = 0;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button_base("checkup-copy", "COPY DIAGNOSTICS", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                let rows = crate::checks::run_checks();
                                let text = crate::checks::diagnostics_text(&rows);
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                                this.toast("Diagnostics copied (no keys or tokens)", pal().lime);
                            }),
                        ),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.))
                            .text_color(hx(p.faint))
                            .child(if at > 0 {
                                format!("checked {}", fmt_ago(at))
                            } else {
                                "running checks…".to_string()
                            }),
                    ),
            );
        if rows.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("Running checks…"),
            );
        }
        for r in rows {
            let color = match r.state {
                crate::checks::CheckState::Pass => p.lime,
                crate::checks::CheckState::Fail => p.rose,
                crate::checks::CheckState::Warn => p.amber,
            };
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .px(px(10.))
                .py(px(7.))
                .rounded(px(9.))
                .bg(hx(p.bg_deep))
                .border_1()
                .border_color(if r.state == crate::checks::CheckState::Fail {
                    hxa(p.rose, 0.4)
                } else {
                    hx(p.border)
                })
                .child(pill(r.state.label(), color, 0.1, color))
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.5))
                        .text_color(hx(p.text))
                        .child(r.name.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(r.detail.clone()),
                );
            match &r.fix {
                crate::checks::FixKind::InstallCli => {
                    row = row.child(
                        button_base("check-fix-install", "FIX · INSTALL", p.cyan, true)
                            .on_click(cx.listener(|this, _, _, cx| this.install_cli(cx))),
                    );
                }
                crate::checks::FixKind::OpenTab(slot) => {
                    let slot = *slot;
                    row = row.child(
                        button_base(
                            format!("check-fix-tab-{}", slot),
                            "FIX · OPEN TAB",
                            p.cyan,
                            true,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.spawn_session(slot, None, true, None, cx);
                        })),
                    );
                }
                crate::checks::FixKind::CopyError => {
                    let detail = r.detail.clone();
                    row = row.child(
                        button_base("check-fix-copy", "FIX · COPY ERROR", p.amber, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                    detail.clone(),
                                ));
                                this.toast("Error copied to clipboard", pal().cyan);
                            }),
                        ),
                    );
                }
                crate::checks::FixKind::OpenConfig => {
                    row = row.child(pill("see CONFIG cards", p.muted, 0.08, p.border_hi));
                }
                crate::checks::FixKind::None => {}
            }
            body = body.child(row);
        }
        card(
            "CHECKUP",
            "health checks · PASS / FAIL with fixes",
            p.lime,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// Today's token use (all accounts, per account) and this month's credits.
    pub(crate) fn budget_usage(&self) -> (u64, [u64; MAX_PROFILES], f64) {
        let now = now_ms();
        let today = crate::util::day_key(now);
        let month: String = today.chars().take(7).collect();
        let mut total = 0u64;
        let mut per = [0u64; MAX_PROFILES];
        let mut credits = 0.0f64;
        for c in self.chats.iter() {
            if c.is_desktop() {
                continue;
            }
            let ts = if c.created_at > 0 {
                c.created_at
            } else {
                c.updated_at
            };
            let key = crate::util::day_key(ts);
            if key == today {
                total = total.saturating_add(c.prompt_tokens);
                if c.slot < MAX_PROFILES {
                    per[c.slot] = per[c.slot].saturating_add(c.prompt_tokens);
                }
            }
            if key.starts_with(&month) {
                credits += c.credits;
            }
        }
        (total, per, credits)
    }
}

impl AppView {
    fn tpl_set_msg(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.tpl_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn tpl_save(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("tplname").trim().to_string();
        let text = self.input_text("tpltext").to_string();
        if name.is_empty() || text.trim().is_empty() {
            self.tpl_set_msg("A template needs a name and text.", false, cx);
            return;
        }
        let mut list = crate::templates::load();
        let res = match list.iter_mut().find(|t| t.name == name) {
            Some(existing) => {
                existing.text = text;
                crate::templates::save(&list).map(|_| format!("Template '{}' saved.", name))
            }
            None => match crate::templates::add(
                &mut list,
                crate::templates::Template {
                    name: name.clone(),
                    text,
                },
            ) {
                Ok(()) => {
                    crate::templates::save(&list).map(|_| format!("Template '{}' added.", name))
                }
                Err(e) => Err(e),
            },
        };
        match res {
            Ok(m) => {
                self.settings_ui.tpl_sel = Some(name);
                self.tpl_set_msg(m, true, cx);
            }
            Err(e) => self.tpl_set_msg(e, false, cx),
        }
    }

    fn tpl_edit(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(t) = crate::templates::load()
            .into_iter()
            .find(|t| t.name == name)
        {
            self.set_input_text("tplname", t.name.clone());
            self.set_input_text("tpltext", t.text);
            self.settings_ui.tpl_sel = Some(t.name);
            self.settings_ui.tpl_msg = Some((
                "Editing template. Change the name or text, then SAVE.".to_string(),
                true,
            ));
            cx.notify();
        }
    }

    fn tpl_delete(&mut self, name: &str, cx: &mut Context<Self>) {
        let mut list = crate::templates::load();
        if crate::templates::remove(&mut list, name) {
            match crate::templates::save(&list) {
                Ok(()) => {
                    if self.settings_ui.tpl_sel.as_deref() == Some(name) {
                        self.settings_ui.tpl_sel = None;
                    }
                    self.tpl_set_msg(format!("Template '{}' deleted.", name), true, cx);
                }
                Err(e) => self.tpl_set_msg(e, false, cx),
            }
        } else {
            self.tpl_set_msg(format!("Template '{}' not found.", name), false, cx);
        }
    }

    fn tpl_move(&mut self, name: &str, up: bool, cx: &mut Context<Self>) {
        let mut list = crate::templates::load();
        if let Some(idx) = list.iter().position(|t| t.name == name) {
            let moved = if up {
                crate::templates::move_up(&mut list, idx)
            } else {
                crate::templates::move_down(&mut list, idx)
            };
            if moved {
                match crate::templates::save(&list) {
                    Ok(()) => {
                        self.settings_ui.tpl_msg = None;
                        cx.notify();
                    }
                    Err(e) => self.tpl_set_msg(e, false, cx),
                }
            }
        }
    }

    fn tpl_import(&mut self, cx: &mut Context<Self>) {
        let raw = self.input_text("tplimport").to_string();
        let imported = match crate::templates::import_json(&raw) {
            Ok(list) => list,
            Err(e) => {
                self.tpl_set_msg(e, false, cx);
                return;
            }
        };
        let mut list = crate::templates::load();
        let mut added = 0usize;
        let mut skipped = 0usize;
        for t in imported {
            let name = t.name.clone();
            if list.iter().any(|x| x.name == name) {
                if let Some(existing) = list.iter_mut().find(|x| x.name == name) {
                    existing.text = t.text;
                }
                skipped += 1;
            } else if crate::templates::add(&mut list, t).is_ok() {
                added += 1;
            }
        }
        match crate::templates::save(&list) {
            Ok(()) => {
                self.clear_input("tplimport");
                self.tpl_set_msg(
                    format!("Imported {} template(s) ({} replaced).", added, skipped),
                    true,
                    cx,
                );
            }
            Err(e) => self.tpl_set_msg(e, false, cx),
        }
    }

    fn tpl_export(&mut self, cx: &mut Context<Self>) {
        let list = crate::templates::load();
        let text = crate::templates::export_json(&list);
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
        self.tpl_set_msg(
            format!(
                "Exported {} template(s) to the clipboard as JSON.",
                list.len()
            ),
            true,
            cx,
        );
    }

    /// TEMPLATES card (item 18): list, add/edit, reorder, delete, import, export.
    fn templates_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let list = crate::templates::load();
        let sel = self.settings_ui.tpl_sel.clone();
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Saved prompts live in templates.json. Write {{fields}} in the text; the DECK message box and `buffdeck-msg ask --template <name> key=value` fill them in."),
            );
        if list.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No templates yet. Add one below."),
            );
        }
        for t in &list {
            let name = t.name.clone();
            let is_sel = sel.as_deref() == Some(name.as_str());
            let fields = crate::templates::fields(&t.text);
            let n_edit = name.clone();
            let n_up = name.clone();
            let n_down = name.clone();
            let n_del = name.clone();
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
                .border_color(if is_sel {
                    hxa(p.violet, 0.6)
                } else {
                    hx(p.border)
                })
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
                                .text_size(px(11.))
                                .text_color(hx(p.text))
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .truncate()
                                .child(one_line(&t.text, 90)),
                        )
                        .when(!fields.is_empty(), |el| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.))
                                    .text_color(hx(p.cyan))
                                    .child(format!("fields: {}", fields.join(", "))),
                            )
                        }),
                )
                .child(
                    button_base(format!("tpl-edit-{}", name), "EDIT", p.cyan, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.tpl_edit(&n_edit, cx))),
                )
                .child(
                    button_base(format!("tpl-up-{}", name), "↑", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| this.tpl_move(&n_up, true, cx)),
                    ),
                )
                .child(
                    button_base(format!("tpl-down-{}", name), "↓", p.muted, false).on_click(
                        cx.listener(move |this, _, _, cx| this.tpl_move(&n_down, false, cx)),
                    ),
                )
                .child(
                    button_base(format!("tpl-del-{}", name), "DELETE", p.rose, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.tpl_delete(&n_del, cx))),
                );
            row = row.child(div().flex_none());
            body = body.child(row);
        }
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(div().w(px(170.)).child(self.input_box(
                    "tplname",
                    "template name",
                    window,
                    cx,
                )))
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "tpltext",
                    "prompt text with {{fields}}",
                    window,
                    cx,
                )))
                .child(
                    button_base("tpl-save", "SAVE TEMPLATE", p.violet, true)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_save(cx))),
                ),
        );
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "tplimport",
                    "paste exported template JSON here",
                    window,
                    cx,
                )))
                .child(
                    button_base("tpl-import", "IMPORT", p.lime, false)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_import(cx))),
                )
                .child(
                    button_base("tpl-export", "EXPORT", p.muted, false)
                        .on_click(cx.listener(|this, _, _, cx| this.tpl_export(cx))),
                ),
        );
        if let Some((m, ok)) = self.settings_ui.tpl_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "TEMPLATES",
            "saved prompts with fill-in fields",
            p.violet,
            body.into_any_element(),
        )
        .into_any_element()
    }
}

fn parse_budget_inputs(
    daily_raw: &str,
    acct_raw: &str,
    month_raw: &str,
    warn: bool,
) -> Result<crate::budgets::BudgetSettings, String> {
    crate::budgets::parse_card_inputs(daily_raw, acct_raw, month_raw, warn, MAX_PROFILES)
}

impl AppView {
    fn set_budget_msg(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.budget_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn budget_save(&mut self, cx: &mut Context<Self>) {
        let daily_raw = self.input_text("budgetdaily").trim().to_string();
        let acct_raw = self.input_text("budgetacct").trim().to_string();
        let month_raw = self.input_text("budgetmonth").trim().to_string();
        let warn = self.settings.budgets.warn_before_send;
        match parse_budget_inputs(&daily_raw, &acct_raw, &month_raw, warn) {
            Ok(b) => {
                self.settings.budgets = b;
                self.save_settings();
                self.set_budget_msg("Budgets saved. Alerts fire once at 80% and 100%.", true, cx);
            }
            Err(e) => self.set_budget_msg(e, false, cx),
        }
    }

    /// BUDGETS card (item 20): daily token and monthly credit limits with progress.
    fn budgets_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        if !self.settings_ui.budget_synced {
            self.settings_ui.budget_synced = true;
            let b = self.settings.budgets.clone();
            self.set_input_text(
                "budgetdaily",
                b.daily_tokens.map(|v| v.to_string()).unwrap_or_default(),
            );
            let mut parts: Vec<String> = Vec::new();
            for (slot, lim) in b.daily_tokens_per_account.iter().enumerate() {
                if let Some(v) = lim
                    && *v > 0
                {
                    parts.push(format!("a{}={}", slot + 1, v));
                }
            }
            self.set_input_text("budgetacct", parts.join(", "));
            self.set_input_text(
                "budgetmonth",
                b.monthly_credits
                    .map(|v| format!("{}", v))
                    .unwrap_or_default(),
            );
        }
        let b = self.settings.budgets.clone();
        let (daily, per, credits) = self.budget_usage();
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Token counts are estimates from step context sizes, not exact billing. Limits are saved in settings.json. Alerts fire once at 80% and once at 100%, then reset on the next local day (tokens) or month (credits)."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(
                        div()
                            .w(px(140.))
                            .child(self.input_box("budgetdaily", "daily tokens (all)", window, cx)),
                    )
                    .child(
                        div()
                            .w(px(200.))
                            .child(self.input_box("budgetacct", "per account: a2=50000", window, cx)),
                    )
                    .child(
                        div()
                            .w(px(150.))
                            .child(self.input_box("budgetmonth", "monthly credits", window, cx)),
                    )
                    .child(
                        button_base("budget-save", "SAVE BUDGETS", p.cyan, true).on_click(
                            cx.listener(|this, _, _, cx| this.budget_save(cx)),
                        ),
                    ),
            );
        let warn = b.warn_before_send;
        let warn_btn = if warn {
            button_base("budget-warn", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.budgets.warn_before_send = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("budget-warn", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.budgets.warn_before_send = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        body = body.child(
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
                                .child("WARN BEFORE SENDING"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .child("Show a warning line in the message box when the target is over its daily budget. The send is still allowed."),
                        ),
                )
                .child(warn_btn),
        );
        let mut rows: Vec<(String, f64, f64)> = Vec::new();
        if let Some(l) = b.daily_tokens {
            rows.push(("ALL ACCOUNTS · TODAY".into(), daily as f64, l as f64));
        }
        for slot in 0..MAX_PROFILES {
            if let Some(l) = b.daily_limit(slot) {
                rows.push((
                    format!("{} · TODAY", self.profiles[slot].name),
                    per[slot] as f64,
                    l as f64,
                ));
            }
        }
        if let Some(l) = b.monthly_credits {
            rows.push(("THIS MONTH · CREDITS".into(), credits, l));
        }
        if rows.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No budget set yet."),
            );
        }
        for (label, used, limit) in rows {
            let st = crate::budgets::status(used, limit);
            let color = if st.percent >= 100.0 {
                p.rose
            } else if st.percent >= 80.0 {
                p.amber
            } else {
                p.lime
            };
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .w_full()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text))
                                    .truncate()
                                    .child(label),
                            )
                            .child(pill("ESTIMATE", p.muted, 0.08, p.border_hi))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(10.))
                                    .text_color(hx(color))
                                    .child(crate::budgets::percent_text(&st)),
                            ),
                    )
                    .child(progress((st.percent / 100.0) as f32, color, 7.)),
            );
        }
        if let Some((m, ok)) = self.settings_ui.budget_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "BUDGETS",
            "token and credit limits with alerts",
            p.amber,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// App tick (item 20): budget alerts once per day/month, plus background
    /// job polling for CONFIG (health checks, CLI update, optional daily check).
    pub fn budget_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let mut dirty = false;
        let cat_at = self.catalog_at();
        if cat_at != self.settings_ui.catalog_seen {
            self.settings_ui.catalog_seen = cat_at;
            dirty = true;
        }
        let upd = self
            .settings_ui
            .update_msg
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(msg) = upd
            && self.settings_ui.update_seen.as_ref() != Some(&msg)
        {
            self.settings_ui.update_seen = Some(msg.clone());
            let (text, color) = if let Some(t) = msg.strip_prefix("ok:") {
                (t.trim().to_string(), pal().lime)
            } else if let Some(t) = msg.strip_prefix("err:") {
                (t.trim().to_string(), pal().rose)
            } else {
                (msg.clone(), pal().cyan)
            };
            self.toast(text, color);
            dirty = true;
        }
        let busy = self.settings_ui.update_busy.load(Ordering::Relaxed);
        if busy != self.settings_ui.update_busy_seen {
            self.settings_ui.update_busy_seen = busy;
            dirty = true;
        }
        // Optional background CLI check (banner only, never installs).
        if self.settings.cli_auto_check
            && (self.settings_ui.auto_check_at == 0
                || now - self.settings_ui.auto_check_at > 6 * 3600 * 1000)
        {
            self.settings_ui.auto_check_at = now;
            let slot = self.settings_ui.update_notice.clone();
            std::thread::spawn(move || {
                if let Some(note) = do_cli_auto_check()
                    && let Ok(mut g) = slot.lock()
                {
                    *g = Some(note);
                }
            });
        }
        let notice = self
            .settings_ui
            .update_notice
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(n) = notice
            && self.settings_ui.notice_seen.as_ref() != Some(&n)
        {
            self.settings_ui.notice_seen = Some(n.clone());
            if self.settings.cli_auto_check {
                self.toast(n.clone(), pal().amber);
                if crate::notify::should_notify(self.window_active, true) {
                    crate::notify::notify("BuffDeck · CLI update", &n);
                }
            }
            dirty = true;
        }
        if now - self.settings_ui.last_budget_tick >= 1500 {
            self.settings_ui.last_budget_tick = now;
            if self.settings.budgets.any_limit() {
                let (daily, per, credits) = self.budget_usage();
                if let Some(local) = crate::util::local_dt(now) {
                    let alerts = self.settings_ui.budget_tracker.evaluate(
                        local.naive_local(),
                        daily,
                        &per,
                        credits,
                        &self.settings.budgets,
                    );
                    for a in alerts {
                        let color = if a.threshold >= 100 {
                            pal().rose
                        } else {
                            pal().amber
                        };
                        self.toast(a.message.clone(), color);
                        if crate::notify::should_notify(self.window_active, true) {
                            crate::notify::notify("BuffDeck · Budget", &a.message);
                        }
                        dirty = true;
                    }
                }
            }
        }
        if dirty {
            cx.notify();
        }
    }
}

impl AppView {
    fn rule_toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut rules = crate::rules::load();
        if let Some(r) = rules.iter_mut().find(|r| r.id == id) {
            r.enabled = !r.enabled;
            match crate::rules::save(&rules) {
                Ok(()) => {
                    self.settings_ui.rules_cache = rules;
                    self.settings_ui.rules_at = now_ms();
                    self.settings_ui.rule_msg = None;
                }
                Err(e) => {
                    self.settings_ui.rule_msg =
                        Some((format!("Could not save rules: {}", e), false))
                }
            }
        }
        cx.notify();
    }

    fn rule_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let mut rules = crate::rules::load();
        let before = rules.len();
        rules.retain(|r| r.id != id);
        if rules.len() != before {
            match crate::rules::save(&rules) {
                Ok(()) => {
                    self.settings_ui.rules_cache = rules;
                    self.settings_ui.rules_at = now_ms();
                    self.settings_ui.rule_msg = Some(("Rule deleted.".into(), true));
                }
                Err(e) => {
                    self.settings_ui.rule_msg =
                        Some((format!("Could not save rules: {}", e), false))
                }
            }
        }
        cx.notify();
    }

    fn rule_add(&mut self, cx: &mut Context<Self>) {
        let name = self.input_text("rulename").trim().to_string();
        let target = self.input_text("ruletarget").trim().to_string();
        let text = self.input_text("ruletext").trim().to_string();
        let time = self.input_text("ruletime").trim().to_string();
        let cool = self.input_text("rulecool").trim().to_string();
        let err = |this: &mut Self, cx: &mut Context<Self>, m: String| {
            this.settings_ui.rule_msg = Some((m, false));
            cx.notify();
        };
        if let Err(e) = crate::rules::validate_name(&name) {
            return err(self, cx, e);
        }
        if target.is_empty() {
            return err(
                self,
                cx,
                "Rule target is empty (for example a4, @reviewers, or PC-B/a1).".into(),
            );
        }
        let trigger = match self.settings_ui.rule_trigger {
            1 => crate::rules::Trigger::TabEnded {
                slot: self.settings_ui.rule_slot.min(MAX_PROFILES - 1),
            },
            2 => {
                let parsed = time.split_once(':').and_then(|(h, m)| {
                    Some((h.trim().parse::<u8>().ok()?, m.trim().parse::<u8>().ok()?))
                });
                match parsed {
                    Some((h, m)) if h <= 23 && m <= 59 => {
                        crate::rules::Trigger::Daily { hh: h, mm: m }
                    }
                    _ => {
                        return err(
                            self,
                            cx,
                            "Daily time must be HH:MM (for example 09:00).".into(),
                        );
                    }
                }
            }
            _ => crate::rules::Trigger::TabIdle {
                slot: self.settings_ui.rule_slot.min(MAX_PROFILES - 1),
            },
        };
        let action = match self.settings_ui.rule_action {
            1 => {
                if text.is_empty() {
                    return err(self, cx, "Template name is empty.".into());
                }
                match crate::templates::load()
                    .into_iter()
                    .find(|t| t.name == text)
                {
                    None => {
                        return err(
                            self,
                            cx,
                            format!(
                                "Template '{}' not found. Add it in the TEMPLATES card first.",
                                text
                            ),
                        );
                    }
                    Some(t) if !crate::templates::fields(&t.text).is_empty() => {
                        return err(
                            self,
                            cx,
                            format!(
                                "Template '{}' has {{{{field}}}} fields; rules cannot fill fields. Use a template with no fields.",
                                text
                            ),
                        );
                    }
                    Some(_) => {}
                }
                crate::rules::RuleAction::SendTemplate {
                    name: text.clone(),
                    values: Default::default(),
                }
            }
            2 => crate::rules::RuleAction::StartSession,
            _ => {
                if text.is_empty() {
                    return err(self, cx, "Rule message is empty.".into());
                }
                crate::rules::RuleAction::SendMessage { text: text.clone() }
            }
        };
        let cooldown = if cool.is_empty() {
            crate::rules::DEFAULT_COOLDOWN_SECS
        } else {
            match cool.parse::<u64>() {
                Ok(v) if v <= 7 * 24 * 3600 => v,
                _ => {
                    return err(
                        self,
                        cx,
                        "Cooldown must be a number of seconds (for example 300).".into(),
                    );
                }
            }
        };
        let mut rules = crate::rules::load();
        rules.push(crate::rules::Rule {
            id: crate::rules::new_rule_id(now_ms(), rules.len() as u32 + 1),
            name,
            trigger,
            target,
            action,
            cooldown_secs: cooldown,
            enabled: true,
            last_run_ms: 0,
            runs_today: 0,
            runs_day: String::new(),
        });
        match crate::rules::save(&rules) {
            Ok(()) => {
                self.settings_ui.rules_cache = rules;
                self.settings_ui.rules_at = now_ms();
                self.settings_ui.rule_msg = Some(("Rule saved.".into(), true));
                self.clear_input("rulename");
                self.clear_input("ruletext");
            }
            Err(e) => {
                self.settings_ui.rule_msg = Some((format!("Could not save rules: {}", e), false));
            }
        }
        cx.notify();
    }

    /// RULES card (item 26): list, add, enable, delete.
    fn rules_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let now = now_ms();
        if now - self.settings_ui.rules_at > 2000 {
            self.settings_ui.rules_cache = crate::rules::load();
            self.settings_ui.rules_at = now;
        }
        let rules = self.settings_ui.rules_cache.clone();
        let today = crate::util::day_key(now);
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Rules live in rules.json. A rule fires at most once per cooldown (default 300 s) and at most 20 times a day. Each run is sent as a message tagged with the rule name, so it shows in the message log. Rules never fire while the target is working, except for the `tab ended` trigger."),
            );
        if rules.is_empty() {
            body = body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.faint))
                    .child("No rules yet. Add one below."),
            );
        }
        for r in &rules {
            let id_toggle = r.id.clone();
            let id_del = r.id.clone();
            let trig = match &r.trigger {
                crate::rules::Trigger::TabIdle { slot } => format!("a{} goes idle", slot + 1),
                crate::rules::Trigger::TabEnded { slot } => format!("a{} ends", slot + 1),
                crate::rules::Trigger::Daily { hh, mm } => format!("daily at {:02}:{:02}", hh, mm),
            };
            let act = match &r.action {
                crate::rules::RuleAction::SendMessage { text } => {
                    format!("send \"{}\"", one_line(text, 30))
                }
                crate::rules::RuleAction::SendTemplate { name, .. } => {
                    format!("send template {}", name)
                }
                crate::rules::RuleAction::StartSession => "start session".into(),
            };
            let runs_today = if r.runs_day == today { r.runs_today } else { 0 };
            let enabled = r.enabled;
            let toggle = if enabled {
                button_base(format!("rule-on-{}", r.id), "ON", p.lime, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.rule_toggle(&id_toggle, cx)))
            } else {
                button_base(format!("rule-on-{}", r.id), "OFF", p.muted, false)
                    .on_click(cx.listener(move |this, _, _, cx| this.rule_toggle(&id_toggle, cx)))
            };
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(if enabled {
                        hx(p.border)
                    } else {
                        hxa(p.border, 0.5)
                    })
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
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.))
                                            .text_color(hx(p.text))
                                            .truncate()
                                            .child(r.name.clone()),
                                    )
                                    .child(pill(trig, p.violet, 0.1, p.violet)),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "→ {} · {} · last run {} · {} run(s) today · cooldown {}s",
                                        r.target,
                                        act,
                                        if r.last_run_ms > 0 {
                                            fmt_ago(r.last_run_ms)
                                        } else {
                                            "never".into()
                                        },
                                        runs_today,
                                        r.cooldown_secs
                                    )),
                            ),
                    )
                    .child(toggle)
                    .child(
                        button_base(format!("rule-del-{}", r.id), "DELETE", p.rose, false)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.rule_delete(&id_del, cx)),
                            ),
                    ),
            );
        }
        // Add form.
        let mut trig_row = div().flex().items_center().gap_1();
        for (n, label) in [(0u8, "TAB IDLE"), (1, "TAB ENDED"), (2, "DAILY")] {
            let active = self.settings_ui.rule_trigger == n;
            trig_row = trig_row.child(
                div()
                    .id(format!("rule-trig-{}", n))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.violet, 0.18)).border_color(hxa(p.violet, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.rule_trigger = n;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(if active { p.violet } else { p.muted }))
                            .child(label),
                    ),
            );
        }
        if self.settings_ui.rule_trigger != 2 {
            for slot in 0..MAX_PROFILES {
                let active = self.settings_ui.rule_slot == slot;
                trig_row = trig_row.child(
                    div()
                        .id(format!("rule-slot-{}", slot))
                        .h(px(26.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .border_1()
                        .when(active, |el| {
                            el.bg(hxa(p.cyan, 0.16)).border_color(hxa(p.cyan, 0.6))
                        })
                        .when(!active, |el| {
                            el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_ui.rule_slot = slot;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(9.))
                                .text_color(hx(if active { p.cyan } else { p.muted }))
                                .child(format!("a{}", slot + 1)),
                        ),
                );
            }
        } else {
            trig_row = trig_row.child(
                div()
                    .w(px(80.))
                    .child(self.input_box("ruletime", "HH:MM", window, cx)),
            );
        }
        let mut act_row = div().flex().items_center().gap_1();
        for (n, label) in [
            (0u8, "SEND MESSAGE"),
            (1, "SEND TEMPLATE"),
            (2, "START SESSION"),
        ] {
            let active = self.settings_ui.rule_action == n;
            act_row = act_row.child(
                div()
                    .id(format!("rule-act-{}", n))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .border_1()
                    .when(active, |el| {
                        el.bg(hxa(p.lime, 0.16)).border_color(hxa(p.lime, 0.6))
                    })
                    .when(!active, |el| {
                        el.bg(hx(p.bg_deep)).border_color(hx(p.border))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_ui.rule_action = n;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(9.))
                            .text_color(hx(if active { p.lime } else { p.muted }))
                            .child(label),
                    ),
            );
        }
        body = body
            .child(div().h(px(2.)))
            .child(section_label("NEW RULE", p.muted));
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(
                    div()
                        .w(px(160.))
                        .child(self.input_box("rulename", "rule name", window, cx)),
                )
                .child(div().w(px(140.)).child(self.input_box(
                    "ruletarget",
                    "target: a4, @team",
                    window,
                    cx,
                )))
                .child(div().flex_1().min_w(px(180.)).child(self.input_box(
                    "ruletext",
                    "message or template name",
                    window,
                    cx,
                )))
                .child(div().w(px(90.)).child(self.input_box(
                    "rulecool",
                    "cooldown s",
                    window,
                    cx,
                ))),
        );
        body = body.child(trig_row).child(act_row).child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.))
                        .text_color(hx(p.faint))
                        .child("Empty cooldown uses 300 s. A template rule fills its {{fields}} only when the template has none."),
                )
                .child(div().flex_1())
                .child(
                    button_base("rule-add", "ADD RULE", p.violet, true).on_click(
                        cx.listener(|this, _, _, cx| this.rule_add(cx)),
                    ),
                ),
        );
        if let Some((m, ok)) = self.settings_ui.rule_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "RULES",
            "run a prompt when a tab goes idle, ends, or on a schedule",
            p.violet,
            body.into_any_element(),
        )
        .into_any_element()
    }

    fn rule_target_slot(&self, target: &str) -> Option<usize> {
        let t = target.trim();
        if let Some(rest) = t.strip_prefix('a')
            && let Ok(n) = rest.parse::<usize>()
            && (1..=MAX_PROFILES).contains(&n)
        {
            return Some(n - 1);
        }
        if let Ok(n) = t.parse::<usize>()
            && (1..=MAX_PROFILES).contains(&n)
        {
            return Some(n - 1);
        }
        self.profiles.iter().find(|p| p.name == t).map(|p| p.slot)
    }

    fn rule_target_working(&self, target: &str) -> bool {
        self.rule_target_slot(target)
            .is_some_and(|slot| self.live[slot].as_ref().is_some_and(|l| l.working))
    }

    /// App tick (item 26): fire rules on tab idle, tab end, and daily times.
    pub fn rules_tick(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        if now - self.settings_ui.last_rules_tick < 200 {
            return;
        }
        self.settings_ui.last_rules_tick = now;
        if now - self.settings_ui.rules_at > 2000 {
            self.settings_ui.rules_cache = crate::rules::load();
            self.settings_ui.rules_at = now;
        }
        // No rules: skip the local-clock lookup and event evaluation on every
        // fast tick, but still track live/working state for the next tick after
        // a rule is added. With rules, a clock failure returns before the
        // transition state is updated, same as before.
        let local_now = if self.settings_ui.rules_cache.is_empty() {
            None
        } else {
            match crate::util::local_dt(now).map(|d| d.naive_local()) {
                Some(dt) => Some(dt),
                None => return,
            }
        };
        let mut events: Vec<crate::rules::Event> = Vec::new();
        for slot in 0..MAX_PROFILES {
            let live_on = self.live[slot].as_ref().is_some_and(|l| l.session.alive());
            let working = live_on && self.live[slot].as_ref().is_some_and(|l| l.working);
            if self.settings_ui.prev_init {
                if self.settings_ui.prev_working[slot] && !working && live_on {
                    events.push(crate::rules::Event::TabIdle(slot));
                }
                if self.settings_ui.prev_live[slot] && !live_on {
                    events.push(crate::rules::Event::TabEnded(slot));
                }
            }
            self.settings_ui.prev_working[slot] = working;
            self.settings_ui.prev_live[slot] = live_on;
        }
        self.settings_ui.prev_init = true;
        let Some(local_now) = local_now else {
            return;
        };
        events.push(crate::rules::Event::Tick(local_now));
        let mut fired: Vec<crate::rules::Rule> = Vec::new();
        let mut refused: Option<String> = None;
        for ev in &events {
            for idx in 0..self.settings_ui.rules_cache.len() {
                if !self.settings_ui.rules_cache[idx].enabled {
                    continue;
                }
                let working = self.rule_target_working(&self.settings_ui.rules_cache[idx].target);
                let mut rule = self.settings_ui.rules_cache[idx].clone();
                match crate::rules::evaluate(&mut rule, ev, working, now, local_now) {
                    Ok(()) => {
                        self.settings_ui.rules_cache[idx] = rule.clone();
                        fired.push(rule);
                    }
                    // Show real refusals in the RULES card; skip conditions
                    // (wrong trigger, cooldown, cap) stay quiet.
                    Err(r) if r == crate::rules::Refusal::TargetWorking => {
                        refused = Some(format!("Rule '{}' refused: {}.", rule.name, r.as_str()));
                    }
                    Err(_) => {}
                }
            }
        }
        let had_refusal = refused.is_some();
        if let Some(msg) = refused {
            // Throttle toasts and desktop notices so a daily rule that keeps
            // hitting a working target does not spam.
            if now - self.settings_ui.last_rule_refusal_ms >= 30_000 {
                self.settings_ui.last_rule_refusal_ms = now;
                self.toast(
                    format!("Rule refused · {}", one_line(&msg, 80)),
                    pal().amber,
                );
                if crate::notify::should_notify(self.window_active, true) {
                    crate::notify::notify("BuffDeck · Rule refused", &msg);
                }
            }
            self.settings_ui.rule_msg = Some((msg, false));
        }
        if had_refusal {
            cx.notify();
        }
        if fired.is_empty() {
            return;
        }
        if let Err(e) = crate::rules::save(&self.settings_ui.rules_cache) {
            self.settings_ui.rule_msg = Some((format!("Could not save rules: {}", e), false));
        }
        self.settings_ui.rules_at = now;
        let mut dirty = false;
        for rule in fired {
            let label = crate::rules::fire_label(&rule);
            let res: Result<(), String> = match &rule.action {
                crate::rules::RuleAction::SendMessage { text } => {
                    let body = format!("[rule \"{}\"] {}", rule.name, text);
                    self.rule_send(&rule.target, &body)
                }
                crate::rules::RuleAction::SendTemplate { name, values } => {
                    match crate::templates::load()
                        .into_iter()
                        .find(|t| t.name == *name)
                    {
                        Some(t) => {
                            let fields = crate::templates::fields(&t.text);
                            let vals: Vec<(String, String)> =
                                values.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                            if fields.is_empty() {
                                self.rule_send(
                                    &rule.target,
                                    &format!("[rule \"{}\"] {}", rule.name, t.text),
                                )
                            } else {
                                match crate::templates::fill(&t.text, &vals) {
                                    Ok(text) => self.rule_send(
                                        &rule.target,
                                        &format!("[rule \"{}\"] {}", rule.name, text),
                                    ),
                                    Err(e) => Err(format!("template '{}': {}", name, e)),
                                }
                            }
                        }
                        None => Err(format!("template '{}' not found", name)),
                    }
                }
                crate::rules::RuleAction::StartSession => match self.rule_target_slot(&rule.target)
                {
                    Some(slot) => {
                        if self.sessions[slot].is_none() {
                            self.spawn_session(slot, None, false, None, cx);
                        }
                        self.control
                            .record_rule_action(&rule.name, &rule.target, "start session");
                        Ok(())
                    }
                    None => Err(format!("target '{}' is not a local tab", rule.target)),
                },
            };
            match res {
                Ok(()) => {
                    self.toast(format!("Rule fired · {}", label), pal().cyan);
                    if crate::notify::should_notify(self.window_active, true) {
                        crate::notify::notify("BuffDeck · Rule", &label);
                    }
                }
                Err(e) => {
                    self.toast(
                        format!("Rule \"{}\" failed: {}", rule.name, one_line(&e, 90)),
                        pal().rose,
                    );
                }
            }
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    fn rule_send(&self, target: &str, body: &str) -> Result<(), String> {
        let resp = self.control.handle_send_ext(
            target,
            body,
            None,
            false,
            0,
            crate::mailbox::DEFAULT_HOLD_MS,
            &crate::control::SendOptions {
                ui_origin: true,
                ..Default::default()
            },
        );
        if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            Ok(())
        } else {
            Err(resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("send failed")
                .to_string())
        }
    }
}

impl AppView {
    fn backup_note(&mut self, msg: impl Into<String>, ok: bool, cx: &mut Context<Self>) {
        self.settings_ui.backup_msg = Some((msg.into(), ok));
        cx.notify();
    }

    fn backup_export(&mut self, cx: &mut Context<Self>) {
        let include_log = self.settings_ui.backup_include_log;
        let include_key = self.settings_ui.backup_include_key;
        let home = config::buffdeck_home();
        let settings_json = match serde_json::to_string_pretty(&self.settings) {
            Ok(s) => s,
            Err(e) => {
                return self.backup_note(format!("Could not encode settings: {}", e), false, cx);
            }
        };
        let msg_text = if include_log {
            std::fs::read_to_string(home.join("messages.json")).ok()
        } else {
            None
        };
        let text = match crate::backup::export_text(
            &settings_json,
            msg_text.as_deref(),
            include_key,
            now_ms(),
        ) {
            Ok(t) => t,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let typed = self.input_text("backuppath").trim().to_string();
        let path = if typed.is_empty() {
            crate::backup::backup_path(&home.join("backups"), now_ms())
        } else {
            let p = std::path::PathBuf::from(&typed);
            if typed.ends_with('/') || p.is_dir() {
                crate::backup::backup_path(&p, now_ms())
            } else {
                p
            }
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                self.set_input_text("backuppath", path.display().to_string());
                self.backup_note(
                    format!(
                        "Exported setup to {}{}.",
                        path.display(),
                        if include_log {
                            " (with the message log)"
                        } else {
                            ""
                        }
                    ),
                    true,
                    cx,
                );
            }
            Err(e) => self.backup_note(format!("Could not write backup: {}", e), false, cx),
        }
    }

    fn backup_import(&mut self, cx: &mut Context<Self>) {
        let typed = self.input_text("backuppath").trim().to_string();
        if typed.is_empty() {
            return self.backup_note(
                "Enter the backup file path in the box, or run EXPORT SETUP first.",
                false,
                cx,
            );
        }
        let text = match std::fs::read_to_string(&typed) {
            Ok(t) => t,
            Err(e) => {
                return self.backup_note(format!("Could not read {}: {}", typed, e), false, cx);
            }
        };
        let backup = match crate::backup::parse_import(&text) {
            Ok(b) => b,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let current = serde_json::to_value(&self.settings).unwrap_or(serde_json::Value::Null);
        let lines = crate::backup::diff_summary(&current, &backup.settings);
        self.settings_ui.import_preview = Some((typed, lines));
        self.settings_ui.backup_msg = None;
        cx.notify();
    }

    fn backup_apply(&mut self, cx: &mut Context<Self>) {
        let Some((path, _)) = self.settings_ui.import_preview.clone() else {
            return;
        };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                return self.backup_note(format!("Could not read {}: {}", path, e), false, cx);
            }
        };
        let backup = match crate::backup::parse_import(&text) {
            Ok(b) => b,
            Err(e) => return self.backup_note(e, false, cx),
        };
        let home = config::buffdeck_home();
        let _ = std::fs::create_dir_all(&home);
        // Timestamped safety backup of the current files first.
        let safety = crate::backup::backup_path(&home.join("backups"), now_ms());
        if let Some(dir) = safety.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let cur_json = serde_json::to_string_pretty(&config::load_settings()).unwrap_or_default();
        let cur_msg = std::fs::read_to_string(home.join("messages.json")).ok();
        if let Ok(safety_text) =
            crate::backup::export_text(&cur_json, cur_msg.as_deref(), true, now_ms())
        {
            let _ = std::fs::write(&safety, safety_text);
        }
        let write = (|| -> Result<(), String> {
            let s = serde_json::to_string_pretty(&backup.settings).map_err(|e| e.to_string())?;
            std::fs::write(home.join("settings.json"), s)
                .map_err(|e| format!("could not write settings.json: {}", e))?;
            if let Some(m) = &backup.messages {
                let m = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
                std::fs::write(home.join("messages.json"), m)
                    .map_err(|e| format!("could not write messages.json: {}", e))?;
            }
            Ok(())
        })();
        if let Err(e) = write {
            return self.backup_note(format!("Import failed: {}", e), false, cx);
        }
        self.reload_settings_after_import();
        // Apply an imported message log to the running router and the panel.
        if backup.messages.is_some() {
            self.control.reload_saved_state();
        }
        self.msg_reply = None;
        self.msg_wait = None;
        self.panel_ui = Default::default();
        self.settings_ui.import_preview = None;
        self.backup_note(
            format!(
                "Imported setup from {}. Previous files are saved in {}.",
                path,
                safety.display()
            ),
            true,
            cx,
        );
        self.last_history_scan_ms = 0;
    }

    fn reload_settings_after_import(&mut self) {
        self.settings = config::load_settings();
        crate::theme::set_theme(&self.settings.theme);
        crate::scale::set_current(self.settings.ui_scale);
        self.notify_prefs = crate::notify::NotifyPrefs {
            reply: self.settings.notify_reply,
            dropped: self.settings.notify_dropped,
            turn_ended: self.settings.notify_turn,
            peer_offline: self.settings.notify_peer,
            desktop: self.settings.notify_desktop,
            autonomy: self.settings.notify_autonomy,
            ..Default::default()
        };
        self.save_settings();
    }

    fn reset_all(&mut self, cx: &mut Context<Self>) {
        if self.input_text("resetconfirm").trim() != "RESET" {
            self.settings_ui.reset_msg =
                Some(("Type RESET in the box, then click RESET ALL.".into(), false));
            cx.notify();
            return;
        }
        let home = config::buffdeck_home();
        match crate::backup::reset_files(&home) {
            Ok(removed) => {
                self.settings = config::Settings::default();
                crate::theme::set_theme(&self.settings.theme);
                crate::scale::set_current(self.settings.ui_scale);
                self.save_settings();
                // Clear the running router and panel state with the saved files.
                self.control.clear_saved_state();
                self.msg_reply = None;
                self.msg_wait = None;
                self.panel_ui = Default::default();
                self.notify_prefs = crate::notify::NotifyPrefs {
                    reply: self.settings.notify_reply,
                    dropped: self.settings.notify_dropped,
                    turn_ended: self.settings.notify_turn,
                    peer_offline: self.settings.notify_peer,
                    desktop: self.settings.notify_desktop,
                    autonomy: self.settings.notify_autonomy,
                    ..Default::default()
                };
                self.settings_ui = SettingsUi::default();
                self.settings_ui.reset_msg = Some((
                    format!(
                        "Reset complete. Removed {} file(s) in {}. CLI profiles, the CLI binary, and logs stay.",
                        removed.len(),
                        home.display()
                    ),
                    true,
                ));
                self.set_input_text("machine", self.settings.machine_name.clone());
                self.set_input_text("port", self.settings.fleet_port.to_string());
                self.clear_input("resetconfirm");
                self.last_history_scan_ms = 0;
                self.last_profiles_refresh_ms = 0;
            }
            Err(e) => {
                self.settings_ui.reset_msg = Some((format!("Reset failed: {}", e), false));
            }
        }
        cx.notify();
    }

    /// BACKUP & RESET card (item 25): export, import with preview, typed reset.
    fn backup_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let include_log = self.settings_ui.backup_include_log;
        let include_key = self.settings_ui.backup_include_key;
        let mut body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("EXPORT SETUP writes one JSON file with settings (theme, PC name, account labels, peers, layout) and, if chosen, the message log. Keys, tokens, CLI credentials, and ctl.env are left out. IMPORT SETUP shows what will change, writes a timestamped backup first, then applies it."),
            );
        let log_btn = if include_log {
            button_base("backup-log", "ON", p.lime, true).on_click(cx.listener(|this, _, _, cx| {
                this.settings_ui.backup_include_log = false;
                cx.notify();
            }))
        } else {
            button_base("backup-log", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_log = true;
                    cx.notify();
                },
            ))
        };
        let key_btn = if include_key {
            button_base("backup-key", "ON", p.amber, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_key = false;
                    cx.notify();
                },
            ))
        } else {
            button_base("backup-key", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings_ui.backup_include_key = true;
                    cx.notify();
                },
            ))
        };
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .child("INCLUDE MESSAGE LOG"),
                        )
                        .child(log_btn),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.text_soft))
                                .child("INCLUDE msg_key (off by default)"),
                        )
                        .child(key_btn),
                ),
        );
        body = body.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(div().flex_1().min_w(px(220.)).child(self.input_box(
                    "backuppath",
                    "backup file path (empty = <home>/backups)",
                    window,
                    cx,
                )))
                .child(
                    button_base("backup-export", "EXPORT SETUP", p.cyan, true)
                        .on_click(cx.listener(|this, _, _, cx| this.backup_export(cx))),
                )
                .child(
                    button_base("backup-import", "IMPORT SETUP", p.amber, false)
                        .on_click(cx.listener(|this, _, _, cx| this.backup_import(cx))),
                ),
        );
        if let Some((path, lines)) = self.settings_ui.import_preview.clone() {
            let mut preview = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(10.))
                .rounded(px(9.))
                .bg(hxa(p.amber, 0.07))
                .border_1()
                .border_color(hxa(p.amber, 0.4))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(10.))
                        .text_color(hx(p.amber))
                        .child(format!("IMPORT PREVIEW · {}", path)),
                );
            if lines.is_empty() {
                preview = preview.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child("No setup changes detected."),
                );
            }
            for l in &lines {
                preview = preview.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.text_soft))
                        .whitespace_normal()
                        .child(l.clone()),
                );
            }
            preview = preview.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button_base("backup-apply", "APPLY IMPORT", p.lime, true)
                            .on_click(cx.listener(|this, _, _, cx| this.backup_apply(cx))),
                    )
                    .child(
                        button_base("backup-cancel", "CANCEL", p.muted, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings_ui.import_preview = None;
                                cx.notify();
                            }),
                        ),
                    ),
            );
            body = body.child(preview);
        }
        if let Some((m, ok)) = self.settings_ui.backup_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        body = body
            .child(div().h(px(4.)))
            .child(section_label("RESET", p.rose))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Clears settings, layout, UI state, message log, history pins and notes, rules, and templates in the BuffDeck home folder. CLI profiles (profiles/ and ~/.config/manicode), the CLI binary, inbox files, and logs stay."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .w(px(170.))
                            .child(self.input_box("resetconfirm", "type RESET to confirm", window, cx)),
                    )
                    .child(
                        button_base("reset-all", "RESET ALL", p.rose, false).on_click(
                            cx.listener(|this, _, _, cx| this.reset_all(cx)),
                        ),
                    ),
            );
        if let Some((m, ok)) = self.settings_ui.reset_msg.clone() {
            body = body.child(msg_row(m, if ok { p.lime } else { p.rose }));
        }
        card(
            "BACKUP & RESET",
            "export, import, or reset the BuffDeck setup",
            p.amber,
            body.into_any_element(),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::more_accounts_control;

    #[test]
    fn more_accounts_control_always_shows_the_hard_cap() {
        for (paid, more) in [(false, false), (false, true), (true, false), (true, true)] {
            let (label, enabled, hint) = more_accounts_control(paid, more);
            assert_eq!(label, "HARD CAP · 1 CLI + 1 DESKTOP");
            assert!(!enabled, "more accounts must never unlock");
            assert!(hint.contains("never unlocked"), "hint is {hint}");
        }
    }
}
