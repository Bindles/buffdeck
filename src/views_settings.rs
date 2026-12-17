use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, OUTER_PAD};
use crate::config::{self, MAX_PROFILES, PROFILE_INPUT_IDS, THEMES};
use crate::theme::{self, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{card, page_header};
use crate::widgets::*;

impl AppView {
    pub fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let cli_ok = config::cli_installed();
        let cli_path = config::cli_bin();
        let install_msg = self.cli_install_msg.lock().ok().and_then(|g| g.clone());
        let installing = self.cli_installing.load(std::sync::atomic::Ordering::Relaxed);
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
                if cli_ok { "installed · v0.2.39 verified" } else { "missing" },
                if cli_ok { p.lime } else { p.rose },
            ));
        for pr in &self.profiles {
            let accent = theme::accent_for_slot(pr.slot);
            cli_body = cli_body.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(hx(p.bg_deep))
                    .border_1()
                    .border_color(hx(p.border))
                    .child(dot(if pr.logged_in { accent } else { p.amber }, false))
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
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(12.))
                                            .text_color(hx(p.text))
                                            .child({
                                                let generic = format!("Account {}", pr.slot + 1);
                                                if pr.name == generic {
                                                    pr.name.clone()
                                                } else {
                                                    format!("Account {} · {}", pr.slot + 1, pr.name)
                                                }
                                            }),
                                    )
                                    .child(if pr.logged_in {
                                        pill("LOGGED IN", p.lime, 0.1, p.lime)
                                    } else {
                                        pill("NOT LOGGED IN", p.amber, 0.1, p.amber)
                                    }),
                            )
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(9.5))
                                    .text_color(hx(p.muted))
                                    .truncate()
                                    .child(format!(
                                        "{} · {}",
                                        pr.config_dir.to_string_lossy(),
                                        pr.email.clone().unwrap_or_else(|| "no login yet".into())
                                    )),
                            ),
                    ),
            );
        }
        cli_body = cli_body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(9.5))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(format!("Each account slot runs its own CLI process with its own FREEBUFF_CONFIG_DIR. Account 1 uses your existing profile. Accounts 2–{} use separate profiles and ask for login on first start.", MAX_PROFILES)),
        );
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
                if cli_ok { "REINSTALL / UPDATE CLI" } else { "INSTALL FREEBUFF CLI v0.2.39" },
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
        scroll = scroll.child(card(
            "CLI ENGINE & ACCOUNTS",
            &format!("official Freebuff CLI · {} account slots per PC", MAX_PROFILES),
            p.cyan,
            cli_body.into_any_element(),
        ));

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
                .child(key_value("DATA FOLDER", crate::stats::shorten_path(&desk.home), p.text_soft));
            if let Some(s) = crate::desktop::fleet_snapshot(desk) {
                if !s.active_title.is_empty() {
                    desk_body = desk_body.child(key_value(
                        "LATEST THREAD",
                        format!("{} · {}", one_line(&s.active_title, 20), s.status_label()),
                        p.text_soft,
                    ));
                }
            }
            desk_body = desk_body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("BuffDeck reads the desktop app's project list and thread info from this folder. Its projects and chats are merged into HISTORY, STATS and FLEET with a DESKTOP badge. Full messages stay in the Freebuff desktop app."),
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
                        .child("When the Freebuff desktop app runs on this PC, its projects and chats appear in HISTORY, STATS and FLEET automatically."),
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
        let mut names_body = div()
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
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .max_w(px(380.))
                            .child(self.input_box("machine", "e.g. Gaming PC, Office PC", window, cx)),
                    )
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
                                    .child(pr.email.clone().unwrap_or_else(|| "not logged in".into())),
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
        let apply_port = button_base("port-apply", "APPLY", p.cyan, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.input_submit("port", window, cx);
            }),
        );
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
                                if self.settings.share_fleet { p.lime } else { p.muted },
                                self.settings.share_fleet && self.fleet_error.is_none(),
                            ))
                            .child(
                                div()
                                    .font_family(FONT_MONO)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.))
                                    .text_color(hx(if self.settings.share_fleet { p.lime } else { p.text_soft }))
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
                    .child(div().w(px(96.)).child(self.input_box("port", "8791", window, cx)))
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
            fleet_body = fleet_body.child(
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
                                (_, _, _) => format!("offline · {}", st.error.clone().unwrap_or_default()),
                            }),
                    )
                    .child(
                        button_base(format!("settings-peer-remove-{}", st.addr), "REMOVE", p.rose, false)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_peer(&addr, cx);
                            })),
                    ),
            );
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
        let apply_key = button_base("msgkey-apply", "SAVE KEY", p.cyan, false).on_click(
            cx.listener(|this, _, window, cx| {
                this.input_submit("msgkey", window, cx);
            }),
        );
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
            .child(key_value("ANSWER A MESSAGE", "buffdeck-msg reply <id> \"answer\"", p.text))
            .child(key_value("RETRY A DROPPED MESSAGE", "buffdeck-msg retry <id>", p.text))
            .child(key_value("STOP WAITING", "buffdeck-msg cancel <id>", p.text))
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
                    .child("Other PCs need SHARE ON LAN on both sides. The turn's answer is sent back when the turn ends, also for a busy tab (each steered message gets its own part). Helper path: <buffdeck_home>/bin/buffdeck-msg"),
            )
            .child(section_label("MESSAGE KEY · LAN SECURITY", p.muted))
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
                            .max_w(px(320.))
                            .child(self.input_box("msgkey", "shared key (same on every PC)", window, cx)),
                    )
                    .child(apply_key),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child("Set the same key on each PC so only your PCs can send prompts to your agents. Leave it empty to accept messages from any LAN host while SHARE ON LAN is on. /fleet stays readable on the LAN."),
            );
        scroll = scroll.child(card(
            "AGENT MESSAGES",
            "agent to agent across accounts and PCs",
            p.cyan,
            msg_body.into_any_element(),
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
                                .child(div().w(px(26.)).h(px(5.)).rounded(px(999.)).bg(hx(pal_t.cyan)))
                                .child(div().w(px(16.)).h(px(5.)).rounded(px(999.)).bg(hx(pal_t.violet)))
                                .child(div().w(px(12.)).h(px(5.)).rounded(px(999.)).bg(hx(pal_t.lime)))
                                .child(div().w(px(10.)).h(px(5.)).rounded(px(999.)).bg(hx(pal_t.pink))),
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
        scroll = scroll.child(card(
            "APPEARANCE",
            "dark neon first · midnight and daylight included",
            p.cyan,
            theme_row.into_any_element(),
        ));

        // ---------------------------------------------------------------- About
        let about_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(key_value("BUFFDECK VERSION", format!("v{}", config::VERSION), p.text))
            .child(key_value(
                "CONFIG HOME",
                config::buffdeck_home().to_string_lossy().to_string(),
                p.text_soft,
            ))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!("Shortcuts: Alt+1 … Alt+{} switch account tabs · click a terminal to type · right-click pastes · Ctrl+Shift+V pastes · Esc leaves an input box. Use the pencil in the right sidebar to edit panels.", MAX_PROFILES)),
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
                        .child(pill("SAVED AUTOMATICALLY", p.muted, 0.08, p.border_hi))
                        .into_any_element(),
                ),
            ))
            .child(scroll)
            .into_any_element()
    }
}
