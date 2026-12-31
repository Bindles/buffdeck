//! Smaller CONFIG cards: Freebuff desktop app, names, agent messages,
//! notifications, prompt queue, and the advanced toggle card.

use gpui_kit::*;

use crate::app::AppView;
use crate::config::{self, MAX_PROFILES, PROFILE_INPUT_IDS};
use crate::notify::EventKind;
use crate::theme::{self, hx, pal};
use crate::util::*;
use crate::views_common::card;
use crate::widgets::*;

impl AppView {
    /// Set the default Visual screen mode from the CONFIG card.
    fn set_visual_default_mode(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        self.settings.visual_default_mode = mode.to_string();
        // Apply immediately when the Visual screen is showing.
        self.visual_ui.mode = self.settings.visual_mode();
        self.save_settings();
        cx.notify();
    }

    /// VISUAL DEFAULTS + QUEUE RECOVERY card: default Visual/Chat mode and the
    /// prompt queue recovery file path.
    pub(super) fn visual_defaults_card(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let v_chat_on = self.settings.visual_default_mode.trim() == "chat";
        let v_overview_on = !v_chat_on;
        let v_overview_btn = button_base(
            "visual-setting-overview",
            "OVERVIEW",
            if v_overview_on { p.lime } else { p.muted },
            v_overview_on,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_visual_default_mode("overview", cx);
        }));
        let v_chat_btn = button_base(
            "visual-setting-chat",
            "CHAT",
            if v_chat_on { p.lime } else { p.muted },
            v_chat_on,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_visual_default_mode("chat", cx);
        }));
        let rec_path = self.settings.queue_recovery_path();
        let visual_body = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .child(section_label("VISUAL DEFAULT MODE", p.muted))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(v_overview_btn)
                    .child(v_chat_btn),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Default mode of the VISUAL screen: Overview shows the desktop-style control room; CHAT opens the graphical chat timeline."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(key_value(
                        "QUEUE RECOVERY PATH",
                        crate::stats::shorten_path(&rec_path.to_string_lossy()),
                        p.text_soft,
                    ))
                    .child(self.input_box(
                        "recoverypath",
                        "e.g. /home/you/.config/buffdeck/prompt_queue_recovery.json",
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Queue recovery path: the file that holds removed prompts. Empty uses the default under the BuffDeck home. Save the box to set it; the next launch loads recovery from there."),
            );
        card(
            "VISUAL DEFAULTS + QUEUE RECOVERY",
            "Visual/Chat mode default and recovery path",
            p.amber,
            visual_body.into_any_element(),
        )
        .into_any_element()
    }

    /// FREEBUFF DESKTOP APP card: desktop data folder, account, latest thread.
    pub(super) fn desktop_card(&self) -> AnyElement {
        let p = pal();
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
        card(
            "FREEBUFF DESKTOP APP",
            "one place for the desktop app and all CLI accounts",
            p.blue,
            desk_body.into_any_element(),
        )
        .into_any_element()
    }

    /// NAMES card: PC name on the fleet page and per-account labels.
    pub(super) fn names_card(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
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
                            .child(self.input_box(id, "Label shown in tabs & fleet", window, cx)),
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
        card(
            "NAMES",
            "how this PC and its accounts are labelled",
            p.violet,
            names_body.into_any_element(),
        )
        .into_any_element()
    }

    /// AGENT MESSAGES card: buffdeck-msg command reference and target notes.
    pub(super) fn agent_messages_card(&self) -> AnyElement {
        let p = pal();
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
        card(
            "AGENT MESSAGES",
            "agent to agent across accounts and PCs",
            p.cyan,
            msg_body.into_any_element(),
        )
        .into_any_element()
    }

    /// NOTIFICATIONS card: per-kind desktop notification switches.
    pub(super) fn notifications_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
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
        // Windows-only option: tray icon with its own balloon path (src/tray).
        let tray_btn = if self.settings.notify_tray {
            button_base("notify-tray", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.set_notify_tray(false, cx);
                },
            ))
        } else {
            button_base("notify-tray", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.set_notify_tray(true, cx);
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
                                .child("TRAY ICON"),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .child("Windows: keep a BuffDeck icon in the system tray and show notices as its balloon (click the icon to open BuffDeck)"),
                        ),
                )
                .child(tray_btn),
        );
        card(
            "NOTIFICATIONS",
            "desktop alerts and the bell list",
            p.violet,
            notify_body.into_any_element(),
        )
        .into_any_element()
    }

    /// ONE layout card: switch between the thin-slice layout and the old screens.
    pub(super) fn one_layout_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let on = self.settings.one_ui;
        let body = div()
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
                            .child("ONE LAYOUT (4 rail buttons: HOME, BOARD, TEAM, SETTINGS)"),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child("Off: these old screens (default). On: the 4-button ONE layout (HOME, BOARD, TEAM, SETTINGS) with the start box and the full team screen."),
                    ),
            )
            .child(if on {
                button_base("one-layout-toggle", "ON", p.lime, true).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.settings.one_ui = false;
                        this.save_settings();
                        cx.notify();
                    },
                ))
            } else {
                button_base("one-layout-toggle", "OFF", p.muted, false).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.settings.one_ui = true;
                        this.save_settings();
                        cx.notify();
                    },
                ))
            });
        card(
            "ONE LAYOUT",
            "HOME start box, factories, board, TEAM and SETTINGS",
            p.cyan,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// PROMPT QUEUE card: opt-in queue switch, queued count, panel button.
    pub(super) fn prompt_queue_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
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
        card(
            "PROMPT QUEUE",
            "held prompts · edit · reorder · local spell fix + free undo",
            p.amber,
            queue_body.into_any_element(),
        )
        .into_any_element()
    }

    /// START MY TOOLS ON LAUNCH card: opt-in local tool start at app launch.
    pub(super) fn start_tools_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let on = self.settings.start_tools_on_launch;
        let toggle = if on {
            button_base("start-tools-toggle", "ON", p.lime, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.start_tools_on_launch = false;
                    this.save_settings();
                    cx.notify();
                },
            ))
        } else {
            button_base("start-tools-toggle", "OFF", p.muted, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.start_tools_on_launch = true;
                    this.save_settings();
                    cx.notify();
                },
            ))
        };
        let body = div()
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
                            .child("START MY TOOLS ON LAUNCH"),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.muted))
                            .whitespace_normal()
                            .child("Off: start nothing. On: when BuffDeck opens, start this PC's tools from pcs.json once. Missing tools are skipped and logged only. No ssh, no remote run."),
                    ),
            )
            .child(toggle);
        card(
            "START MY TOOLS ON LAUNCH",
            "start this PC's listed tools once when BuffDeck opens",
            p.cyan,
            body.into_any_element(),
        )
        .into_any_element()
    }

    /// ADVANCED toggle card: shows or hides templates, budgets, rules, backup,
    /// checkup and shortcut remapping.
    pub(super) fn advanced_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let adv_label = if self.settings_advanced {
            "HIDE ADVANCED"
        } else {
            "SHOW ADVANCED"
        };
        card(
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
        )
        .into_any_element()
    }
}
