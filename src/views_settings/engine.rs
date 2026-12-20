//! CONFIG "CLI engine & Freebuff account" card: engine status, account rows
//! (HOLD, USE, SIGN IN, LOCK, LOG OUT), CLI install and update controls, and
//! the ALLOW MORE ACCOUNTS hard-cap control.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::config::{self, MAX_PROFILES};
use crate::theme::{self, hx, hxa, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

use super::msg_row;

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
    /// CLI ENGINE & FREEBUFF ACCOUNT card: engine status, account rows, install
    /// and update controls, and the desktop sign-in note.
    pub(super) fn cli_engine_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        card(
            "CLI ENGINE & FREEBUFF ACCOUNT",
            &format!(
                "official Freebuff CLI · 1 CLI account on at a time · {} local slots",
                MAX_PROFILES
            ),
            p.cyan,
            cli_body.into_any_element(),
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
