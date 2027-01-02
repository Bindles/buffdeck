//! ONE AGENTS: the folded agent view, inside the BuffDeck shell.
//!
//! Needs queue on top, then the PC lines and one row per agent with its last
//! line, stale with last-seen time, and Unknown never shown as zero. Send,
//! answer and stop use BuffDeck's own doors. The model lives in
//! `src/agent_drive.rs`.

use std::time::Instant;

use super::style::{BODY, CARD, CONTROL, LG, LINE, MD, MONO, SM, SMALL, TITLE, XS, pal, pc_color};
use super::{help_line, one_btn, page_header, pill, section_card};
use crate::agent_drive::{self as drive, ActionResult, Bucket, DriveGroup, DriveRow, LastLines};
use crate::app::AppView;
use crate::needs_you::{NeedsItem, Owner, local_stamp};
use crate::theme::{hx, hxa, mix};
use crate::widgets::{FONT_MONO, FONT_UI};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// UI state of the folded agent view (selection reuses `AppView::agents_selected`).
#[derive(Clone, Debug, Default)]
pub struct AgentDriveUi {
    /// Row key waiting for the explicit Stop confirm.
    pub stop_confirm: Option<String>,
    /// Need id whose typed reply composer is open.
    pub answer_to: Option<String>,
    /// Chat title the send box addresses (set when a chat row is selected).
    pub send_to: Option<String>,
    /// Result of the last send, answer or stop action.
    pub result: Option<DriveResultView>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DriveResultView {
    pub target: String,
    pub ok: bool,
    pub text: String,
    pub ms: f64,
}

impl DriveResultView {
    fn line(&self) -> String {
        format!("{} · {:.1} ms", self.text, self.ms)
    }
}

fn bucket_color(b: Bucket) -> u32 {
    let p = pal();
    match b {
        Bucket::Working => p.ok,
        Bucket::Waiting => p.highlight,
        Bucket::Stale => p.warn,
        Bucket::Off => p.dim,
        Bucket::Unknown => p.dim,
    }
}

fn badge_color(badge: &str) -> u32 {
    let p = pal();
    match badge {
        "Blocked" => p.warn,
        "Task failed" | "Process dead" => p.bad,
        _ => p.dim,
    }
}

fn readable(value: &str) -> String {
    match value.trim() {
        "" | "-" => "Unknown".to_string(),
        other => other.to_string(),
    }
}

fn stop_hint(row: &DriveRow) -> &'static str {
    if row.stop_side_agent {
        "Stops the running side agent through BuffDeck's stop door."
    } else {
        match row.kind.as_str() {
            "chat" => "BuffDeck has no chat-stop door yet (chat-stop is reserved, not built).",
            "lane" => "No lane stop door in its agent view.",
            "cli" => "Only a running side agent has a real stop door.",
            _ => "No stop door for this row kind.",
        }
    }
}

fn result_from(res: ActionResult) -> DriveResultView {
    DriveResultView {
        target: String::new(),
        ok: res.ok,
        text: res.text,
        ms: res.ms,
    }
}

impl AppView {
    /// Select (or keep) one agent row and reset its action drafts when the
    /// selection changes.
    pub fn agent_drive_select(&mut self, key: &str, chat: Option<&str>, cx: &mut Context<Self>) {
        let changed = self.agents_selected.as_deref() != Some(key);
        self.agents_selected = Some(key.to_string());
        if changed {
            self.one.drive.stop_confirm = None;
            self.one.drive.answer_to = None;
            self.clear_input("avsend");
            self.clear_input("avneed");
        }
        self.one.drive.send_to = chat.map(str::to_string);
        cx.notify();
    }

    /// Answer one need through BuffDeck's live answer door and record the
    /// measured result.
    pub fn agent_drive_answer(&mut self, id: &str, choice: &str, cx: &mut Context<Self>) {
        let started = Instant::now();
        let now = crate::util::now_ms();
        let out = self.needs_answer_by_id(id, choice, now);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let view = match out {
            Ok(msg) => {
                self.one.drive.answer_to = None;
                self.clear_input("avneed");
                DriveResultView {
                    target: id.to_string(),
                    ok: true,
                    text: msg,
                    ms,
                }
            }
            Err(e) => DriveResultView {
                target: id.to_string(),
                ok: false,
                text: format!("fail: {e}"),
                ms,
            },
        };
        self.one.drive.result = Some(view);
        drive::invalidate_lastlines();
        cx.notify();
    }

    /// Send the typed reply for the armed need composer (`avneed`, Enter).
    pub fn agent_drive_answer_draft(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.one.drive.answer_to.clone() else {
            return;
        };
        let text = self.input_text("avneed").trim().to_string();
        if text.is_empty() {
            self.toast("Type a reply first", pal().warn);
            cx.notify();
            return;
        }
        self.agent_drive_answer(&id, &text, cx);
    }

    /// Send the line in the `avsend` box to one chat through `agent do
    /// chat-send` (with BuffDeck's confirm-token retry).
    pub fn agent_drive_send_to(&mut self, chat: &str, cx: &mut Context<Self>) {
        let text = self.input_text("avsend").trim().to_string();
        let dir = crate::buffy_ctl::loop_dir();
        let res = drive::send_line(&dir, chat, &text);
        let ok = res.ok;
        if ok {
            self.clear_input("avsend");
        }
        self.one.drive.result = Some(DriveResultView {
            target: format!("send:{chat}"),
            ok,
            text: res.text,
            ms: res.ms,
        });
        drive::invalidate_lastlines();
        cx.notify();
    }

    /// Send the `avsend` box to the chat selected right now (Enter in the box).
    pub fn agent_drive_send_draft(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.one.drive.send_to.clone() else {
            self.toast("Pick a chat row first", pal().warn);
            cx.notify();
            return;
        };
        self.agent_drive_send_to(&chat, cx);
    }

    /// Run the confirmed stop for one row. Only a running side agent is really
    /// stopped; everything else reports BuffDeck's honest refusal.
    pub fn agent_drive_stop_row(&mut self, row: &DriveRow, cx: &mut Context<Self>) {
        let dir = crate::buffy_ctl::loop_dir();
        let res = drive::stop_row(
            &dir,
            &row.kind,
            &row.name,
            row.stop_side_agent,
            true,
            crate::util::now_ms(),
        );
        self.one.drive.stop_confirm = None;
        let mut view = result_from(res);
        view.target = row.key.clone();
        self.one.drive.result = Some(view);
        drive::invalidate_lastlines();
        cx.notify();
    }

    /// Re-read the sources now (button or `r`).
    pub fn agent_drive_refresh(&mut self, cx: &mut Context<Self>) {
        drive::invalidate_lastlines();
        self.drive_refresh_ms = 0;
        cx.notify();
    }

    /// Root keys on AGENTS: Esc cancels the confirm / reply composer / detail;
    /// `r` refreshes. Ctrl and Alt fall through to global shortcuts.
    pub fn agent_drive_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let alt = ks.modifiers.alt;
        if ctrl || alt {
            return false;
        }
        match ks.key.as_str() {
            "escape" => {
                if self.one.drive.stop_confirm.is_some() || self.one.drive.answer_to.is_some() {
                    self.one.drive.stop_confirm = None;
                    self.one.drive.answer_to = None;
                    self.clear_input("avneed");
                    cx.notify();
                    true
                } else if self.agents_selected.is_some() {
                    self.agents_selected = None;
                    self.one.drive.send_to = None;
                    self.clear_input("avsend");
                    cx.notify();
                    true
                } else {
                    false
                }
            }
            "r" => {
                self.agent_drive_refresh(cx);
                true
            }
            _ => false,
        }
    }

    /// The folded agent view inside the ONE shell.
    pub fn render_one_agent_drive(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let now = crate::util::now_ms();
        let width = f32::from(window.viewport_size().width);
        let narrow = width < 560.;
        let compact = width < 900.;

        let lastlines: LastLines = drive::lastlines_cached();
        let agents = drive::build_agents(&self.dashboard.agents, &lastlines, now);
        let ready = self.dashboard.at > 0;
        let needs: Vec<NeedsItem> = self.needs.items.clone();
        let needs_read_ms = self.needs_last_scan_ms;
        let selected = self.agents_selected.clone();
        let result = self.one.drive.result.clone();
        let answer_to = self.one.drive.answer_to.clone();
        let stop_confirm = self.one.drive.stop_confirm.clone();
        let gate_open = self.settings.freebuff_ack && self.settings.freebuff_automation_ack;
        let answer_draft = self.input_text("avneed").to_string();
        let send_draft = self.input_text("avsend").to_string();

        // Drop a selection whose row vanished from the snapshot.
        let selected = match selected {
            Some(key)
                if agents
                    .groups
                    .iter()
                    .any(|g| g.rows.iter().any(|r| r.key == key)) =>
            {
                Some(key)
            }
            Some(_) => {
                self.agents_selected = None;
                self.one.drive.send_to = None;
                self.one.drive.stop_confirm = None;
                None
            }
            None => None,
        };

        let at = self.dashboard.agents.at_clock();
        let at = if at.trim().is_empty() || at == "Unknown" {
            "at Unknown".to_string()
        } else {
            format!("at {at}")
        };
        let counts_line = if !ready {
            "Reading agents…".to_string()
        } else if agents.known {
            let c = &agents.counts;
            format!(
                "{} agents · {} working · {} waiting · {} stale · {} off · {} unknown",
                c.total, c.working, c.waiting, c.stale, c.off, c.unknown
            )
        } else {
            format!("{} agents · Unknown counts", agents.counts.total)
        };
        let header = page_header("Agents", &format!("{counts_line} · {at}"), None);

        // ---- Result line (last action) --------------------------------------
        let mut result_el = None;
        if let Some(r) = &result {
            let color = if r.ok { p.ok } else { p.bad };
            result_el = Some(
                div()
                    .id("drive-result")
                    .w_full()
                    .min_w_0()
                    .px(px(SM))
                    .py(px(6.))
                    .rounded(px(CONTROL))
                    .border_1()
                    .border_color(hxa(color, 0.45))
                    .bg(hxa(color, 0.06))
                    .font_family(FONT_MONO)
                    .text_size(px(SMALL))
                    .text_color(hx(color))
                    .whitespace_normal()
                    .child(r.line())
                    .into_any_element(),
            );
        }

        // ---- Needs queue on top ---------------------------------------------
        let needs_accent = if needs.is_empty() { p.dim } else { p.bad };
        let needs_sub = if needs_read_ms == 0 {
            "reading questions…".to_string()
        } else {
            format!(
                "{} waiting · last read {}",
                needs.len(),
                local_stamp(needs_read_ms)
            )
        };
        let mut needs_body = div().flex().flex_col().gap(px(SM)).w_full().min_w_0();
        if needs.is_empty() {
            let line = if needs_read_ms == 0 {
                "Reading questions…".to_string()
            } else {
                format!(
                    "Nothing needs you · last read {}",
                    local_stamp(needs_read_ms)
                )
            };
            needs_body = needs_body.child(help_line(&line));
        }
        for item in &needs {
            let opts = drive::need_options(item);
            let takes_text = drive::need_takes_text(item);
            let read_only = drive::need_read_only(item);
            let waited = drive::need_waited(item, now);
            let src = drive::need_source_label(item);
            let sender = item.source.sender.trim();
            let mut meta = if src.is_empty() {
                "source unknown".to_string()
            } else {
                src
            };
            if !sender.is_empty() && !sender.eq_ignore_ascii_case("unknown") {
                meta.push_str(&format!(" · sender {sender}"));
            }
            meta.push_str(&format!(" · waited {waited}"));
            let recommended = item
                .decision
                .recommendation
                .clone()
                .filter(|r| opts.iter().any(|o| o == r));
            let reason = item
                .decision
                .reason
                .clone()
                .filter(|r| !r.trim().is_empty());
            let accent = if read_only { p.dim } else { p.warn };
            let mut card = div()
                .id(format!("drive-need-{}", item.id))
                .flex()
                .flex_col()
                .gap(px(XS))
                .w_full()
                .min_w_0()
                .p(px(SM))
                .rounded(px(CONTROL))
                .border_1()
                .border_color(hx(p.border))
                .bg(hx(p.inset))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(SM))
                        .min_w_0()
                        .child(pill(
                            drive::need_kind_label(item.kind),
                            accent,
                            0.12,
                            accent,
                        ))
                        .when(read_only, |d| {
                            d.child(pill(
                                if matches!(item.decision.owner, Owner::Sender) {
                                    "Status update"
                                } else {
                                    "Read-only"
                                },
                                p.dim,
                                0.10,
                                p.dim,
                            ))
                        })
                        .child(
                            div()
                                .min_w_0()
                                .when(narrow, |d| d.w_full().flex_none())
                                .when(!narrow, |d| d.flex_1())
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .whitespace_normal()
                                .child(meta),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(hx(p.text))
                        .whitespace_normal()
                        .child(item.question.clone()),
                );
            if let Some(pick) = &recommended {
                let by = item.decision.suggested_by.as_deref().unwrap_or("Sender");
                card = card.child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(BODY))
                        .text_color(hx(p.accent))
                        .whitespace_normal()
                        .child(format!("{by}’s pick · {pick}")),
                );
            }
            if let Some(why) = &reason {
                card = card.child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(SMALL))
                        .text_color(hx(p.secondary))
                        .whitespace_normal()
                        .child(why.clone()),
                );
            }
            if read_only {
                let line = if matches!(item.decision.owner, Owner::Sender) {
                    "Status update · sender clears this. No reply path here."
                } else if matches!(item.kind, crate::needs_you::NeedKind::FlockBlocked) {
                    "Read-only here · its source gives no reply path. The sender clears it."
                } else {
                    "No reply path here · Unknown choice path."
                };
                card = card.child(help_line(line));
            }
            if !opts.is_empty() {
                let mut buttons = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SM))
                    .min_w_0();
                for (oi, opt) in opts.iter().enumerate() {
                    let is_pick = recommended.as_deref() == Some(opt.as_str());
                    let clicked_id = item.id.clone();
                    let clicked_choice = opt.clone();
                    buttons = buttons.child(
                        one_btn(
                            format!("drive-opt-{}-{}", item.id, oi),
                            format!("{}. {}", oi + 1, opt),
                            p.accent,
                            is_pick,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.agent_drive_answer(&clicked_id, &clicked_choice, cx);
                        })),
                    );
                }
                card = card.child(buttons);
            }
            if takes_text {
                let armed = answer_to.as_deref() == Some(item.id.as_str());
                if armed {
                    let placeholder = "Type your reply…";
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(SM))
                            .w_full()
                            .min_w_0()
                            .p(px(SM))
                            .rounded(px(CONTROL))
                            .border_1()
                            .border_color(hxa(p.accent, 0.55))
                            .bg(hxa(p.background, 0.85))
                            .child(
                                div()
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.secondary))
                                    .whitespace_normal()
                                    .child(format!(
                                        "Reply to this ask · {}",
                                        if answer_draft.trim().is_empty() {
                                            "type your words, then Send"
                                        } else {
                                            "ready to send"
                                        }
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .when(narrow, |d| d.flex_col())
                                    .when(!narrow, |d| d.items_center())
                                    .gap(px(SM))
                                    .w_full()
                                    .min_w_0()
                                    .child(div().flex_1().min_w_0().child(self.input_box(
                                        "avneed",
                                        placeholder,
                                        window,
                                        cx,
                                    )))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(SM))
                                            .flex_none()
                                            .child(
                                                one_btn("drive-answer-send", "Send", p.ok, true)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        cx.stop_propagation();
                                                        this.agent_drive_answer_draft(cx);
                                                    })),
                                            )
                                            .child(
                                                one_btn(
                                                    "drive-answer-cancel",
                                                    "Cancel",
                                                    p.dim,
                                                    false,
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    this.one.drive.answer_to = None;
                                                    this.clear_input("avneed");
                                                    cx.notify();
                                                })),
                                            ),
                                    ),
                            ),
                    );
                } else {
                    let clicked_id = item.id.clone();
                    card = card.child(
                        one_btn(
                            format!("drive-write-{}", item.id),
                            "Write reply",
                            p.accent,
                            false,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.one.drive.answer_to = Some(clicked_id.clone());
                                this.one.drive.stop_confirm = None;
                                this.clear_input("avneed");
                                this.focus_input("avneed", window, cx);
                                cx.notify();
                            },
                        )),
                    );
                }
            }
            if let Some(r) = &result
                && r.target == item.id
            {
                let color = if r.ok { p.ok } else { p.bad };
                card = card.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(color))
                        .whitespace_normal()
                        .child(r.line()),
                );
            }
            needs_body = needs_body.child(card);
        }
        let needs_card = section_card(
            "Needs queue",
            &needs_sub,
            needs_accent,
            needs_body.into_any_element(),
        );

        // ---- Agents summary --------------------------------------------------
        let c = &agents.counts;
        let tiles: [(Bucket, usize); 5] = [
            (Bucket::Working, c.working),
            (Bucket::Waiting, c.waiting),
            (Bucket::Stale, c.stale),
            (Bucket::Off, c.off),
            (Bucket::Unknown, c.unknown),
        ];
        let mut tiles_row = div().flex().flex_wrap().gap(px(SM)).w_full().min_w_0();
        for (bucket, n) in tiles {
            let color = if agents.known {
                bucket_color(bucket)
            } else {
                p.dim
            };
            let value = if agents.known {
                n.to_string()
            } else {
                "Unknown".to_string()
            };
            tiles_row = tiles_row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w(px(if narrow { 84. } else { 92. }))
                    .p(px(SM))
                    .rounded(px(CONTROL))
                    .bg(hxa(color, 0.065))
                    .border_1()
                    .border_color(hxa(color, 0.22))
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(if agents.known { TITLE } else { BODY }))
                            .line_height(px(if agents.known { 26. } else { 20. }))
                            .text_color(hx(if agents.known && n == 0 { p.dim } else { color }))
                            .whitespace_normal()
                            .child(value),
                    )
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(SMALL))
                            .text_color(hx(p.secondary))
                            .child(bucket.label()),
                    ),
            );
        }
        let mut agents_summary = tiles_row;
        if !agents.unknown_sources.is_empty() {
            agents_summary = agents_summary.child(
                div()
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.warn))
                    .whitespace_normal()
                    .child(super::agents::unknown_line(&self.dashboard.agents)),
            );
        }
        if agents.groups.is_empty() {
            let line = if !ready {
                "Reading agents…"
            } else if self.dashboard.agents.agents.is_empty() {
                "No agents yet."
            } else {
                "No agents reported."
            };
            agents_summary = agents_summary.child(help_line(line));
        }
        let summary_card = section_card(
            "Agents",
            &format!("{} listed · {at}", agents.counts.total),
            p.accent,
            agents_summary.into_any_element(),
        );

        // ---- PC groups with their lines and rows ----------------------------
        let mut groups = div().flex().flex_col().gap(px(SM)).w_full().min_w_0();
        for (gi, group) in agents.groups.iter().enumerate() {
            groups = groups.child(render_pc_group(
                gi,
                group,
                &agents,
                self,
                window,
                cx,
                &selected,
                &result,
                &stop_confirm,
                gate_open,
                &send_draft,
                narrow,
                compact,
                now,
            ));
        }

        let mut body = div()
            .id("one-agent-drive-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(SM))
            .px(px(MD))
            .pt(px(MD))
            .pb(px(24.))
            .font_family(FONT_UI)
            .text_size(px(BODY))
            .line_height(px(LINE))
            .child(header)
            .when_some(result_el, |d, r| d.child(r))
            .child(needs_card)
            .child(summary_card)
            .child(groups)
            .child(help_line(
                "Send, answer and stop use BuffDeck's own doors. State comes from agents.json; last lines come from CLI chats, lane logs and side-agent logs. A missing source reads Unknown.",
            ));
        body = body.child(
            div()
                .font_family(FONT_MONO)
                .text_size(px(MONO))
                .text_color(hx(p.dim))
                .whitespace_normal()
                .child(format!(
                    "Sources read {}{}",
                    local_stamp(now),
                    if needs_read_ms > 0 {
                        format!(" · questions read {}", local_stamp(needs_read_ms))
                    } else {
                        String::new()
                    }
                )),
        );
        body.into_any_element()
    }
}

/// Render one PC card: its single PC line and every agent row inside it.
#[allow(clippy::too_many_arguments)]
fn render_pc_group(
    gi: usize,
    group: &DriveGroup,
    agents: &drive::DriveAgents,
    view: &AppView,
    window: &mut Window,
    cx: &mut Context<AppView>,
    selected: &Option<String>,
    result: &Option<DriveResultView>,
    stop_confirm: &Option<String>,
    gate_open: bool,
    send_draft: &str,
    narrow: bool,
    compact: bool,
    now: i64,
) -> AnyElement {
    let p = pal();
    let tint = pc_color(&group.pc);
    let line = if agents.known {
        group.line()
    } else {
        group.unknown_line()
    };
    let mut rows = div().flex().flex_col().w_full().min_w_0();
    for (ri, row) in group.rows.iter().enumerate() {
        rows = rows.child(render_row(
            gi,
            ri,
            row,
            view,
            window,
            cx,
            selected,
            result,
            stop_confirm,
            gate_open,
            send_draft,
            narrow,
            compact,
            now,
        ));
    }
    div()
        .id(format!("drive-pc-{gi}"))
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .rounded(px(CARD))
        .bg(hx(p.panel))
        .border_1()
        .border_color(hx(p.border))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .w_full()
                .min_w_0()
                .px(px(MD))
                .py(px(SM))
                .bg(hxa(tint, 0.07))
                .border_b_1()
                .border_color(hx(p.border))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SM))
                        .child(
                            div()
                                .flex_none()
                                .w(px(3.))
                                .h(px(LG))
                                .rounded(px(CONTROL))
                                .bg(hx(tint)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(SMALL))
                                .line_height(px(18.))
                                .text_color(hx(p.text))
                                .whitespace_normal()
                                .child(line),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_UI)
                        .text_size(px(SMALL))
                        .text_color(hx(p.dim))
                        .whitespace_normal()
                        .child(if compact {
                            "Tap a row for its detail, send, answer and stop."
                        } else {
                            "Tap a row to open its detail, last line and actions."
                        }),
                ),
        )
        .child(rows)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_row(
    gi: usize,
    ri: usize,
    row: &DriveRow,
    view: &AppView,
    window: &mut Window,
    cx: &mut Context<AppView>,
    selected: &Option<String>,
    result: &Option<DriveResultView>,
    stop_confirm: &Option<String>,
    gate_open: bool,
    send_draft: &str,
    narrow: bool,
    compact: bool,
    now: i64,
) -> AnyElement {
    let p = pal();
    let is_sel = selected.as_deref() == Some(row.key.as_str());
    let state_col = bucket_color(row.state);
    let is_chat = row.kind == "chat";
    let chat_target = is_chat.then(|| row.name.clone());
    let key_click = row.key.clone();

    let age_text = if row.stale {
        format!(
            "last seen {}",
            row.last_seen.as_deref().unwrap_or("Unknown")
        )
    } else if row.age == "Unknown" {
        "Unknown".to_string()
    } else {
        row.age.clone()
    };

    let head = div()
        .id(format!("drive-row-{gi}-{ri}"))
        .flex()
        .flex_col()
        .gap(px(XS))
        .w_full()
        .min_w_0()
        .px(px(MD))
        .py(px(SM))
        .cursor_pointer()
        .when(is_sel, |d| d.bg(hx(mix(p.panel, p.accent, 0.07))))
        .hover(|s| s.bg(hx(p.hover)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.agent_drive_select(&key_click, chat_target.as_deref(), cx);
        }))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(SM))
                .w_full()
                .min_w_0()
                .child(pill(row.state.label(), state_col, 0.10, state_col))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(SM))
                                .min_w_0()
                                .child(
                                    div()
                                        .font_family(FONT_UI)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(BODY))
                                        .text_color(hx(if row.state == Bucket::Unknown {
                                            p.dim
                                        } else {
                                            p.text
                                        }))
                                        .whitespace_normal()
                                        .child(row.name.clone()),
                                )
                                .when_some(row.badge.clone(), |d, b| {
                                    let bc = badge_color(&b);
                                    d.child(pill(b, bc, 0.12, bc))
                                })
                                .when(!row.stale && row.age == "Unknown", |d| {
                                    d.child(pill("Unknown age", p.dim, 0.10, p.dim))
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .whitespace_normal()
                                .child(format!(
                                    "{} · {}{}",
                                    row.kind_label,
                                    readable(&row.detail),
                                    if row.last_seen.is_some() {
                                        format!(" · since {}", row.since)
                                    } else {
                                        String::new()
                                    }
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .font_family(FONT_MONO)
                        .text_size(px(MONO))
                        .text_color(hx(if row.stale { p.warn } else { p.dim }))
                        .whitespace_nowrap()
                        .child(age_text),
                ),
        )
        .when_some(row.last_line.clone(), |d, line| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .text_size(px(SMALL))
                            .text_color(hx(if row.state == Bucket::Unknown {
                                p.dim
                            } else {
                                p.secondary
                            }))
                            .whitespace_normal()
                            .child(line),
                    )
                    .when(!narrow, |d| {
                        d.child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(MONO))
                                .text_color(hx(p.dim))
                                .child(format!(
                                    "last line · {}",
                                    row.last_line_source.as_deref().unwrap_or("source unknown")
                                )),
                        )
                    }),
            )
        })
        .when(row.last_line.is_none(), |d| {
            d.child(
                div()
                    .font_family(FONT_UI)
                    .text_size(px(SMALL))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .child(format!(
                        "detail · {} (no text source)",
                        readable(&row.detail)
                    )),
            )
        });

    let mut container = div()
        .id(format!("drive-row-wrap-{gi}-{ri}"))
        .flex()
        .flex_col()
        .w_full()
        .min_w_0()
        .border_b_1()
        .border_color(hx(p.border))
        .child(head);

    if is_sel {
        let recon = crate::agent_view::AgentRow {
            name: row.name.clone(),
            kind: row.kind.clone(),
            pc: row.pc.clone(),
            state: row.raw_state.clone(),
            since: row.since.clone(),
            detail: row.detail.clone(),
        };
        let det = crate::agent_view::detail_for(&recon, now);
        let fields: [(&str, String); 6] = [
            ("Name", row.name.clone()),
            ("Detail", readable(&row.detail)),
            (
                "Since",
                if row.since == "-" {
                    "Unknown".to_string()
                } else if row.stale {
                    format!("{} · last seen · {}", row.since, row.age)
                } else if row.age == "Unknown" {
                    row.since.clone()
                } else {
                    format!("{} · {}", row.since, row.age)
                },
            ),
            ("State file", readable(&det.state_file)),
            (
                "Last line",
                row.last_line
                    .clone()
                    .or_else(|| {
                        let l = det.last_line.trim();
                        (!l.is_empty()).then(|| l.to_string())
                    })
                    .unwrap_or_else(|| "Unknown".to_string()),
            ),
            ("Job or file", readable(&det.job_or_file)),
        ];
        let mut detail_body = div()
            .flex()
            .flex_col()
            .gap(px(XS))
            .w_full()
            .min_w_0()
            .px(px(MD))
            .py(px(SM))
            .bg(hx(p.inset))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(MONO))
                    .text_color(hx(p.accent))
                    .child(format!(
                        "AGENT DETAIL · {} · {}{}",
                        drive::display_pc(&row.pc),
                        row.kind_label,
                        row.badge
                            .as_deref()
                            .map(|b| format!(" · {b}"))
                            .unwrap_or_default()
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(XS))
                    .w_full()
                    .min_w_0()
                    .children(fields.map(|(label, value)| {
                        div()
                            .flex()
                            .when(narrow, |d| d.flex_col())
                            .when(!narrow, |d| d.items_start())
                            .gap(px(SM))
                            .w_full()
                            .min_w_0()
                            .child(
                                div()
                                    .flex_none()
                                    .when(!narrow, |d| d.w(px(96.)))
                                    .font_family(FONT_UI)
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.dim))
                                    .child(label.to_string()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(FONT_UI)
                                    .text_size(px(SMALL))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(value),
                            )
                    })),
            );

        // Send, only for Freebuff chat rows, through `agent do chat-send`.
        if is_chat {
            let chat_name = row.name.clone();
            let placeholder = format!("Message {}…", row.name);
            detail_body = detail_body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(XS))
                    .w_full()
                    .min_w_0()
                    .pt(px(XS))
                    .border_t_1()
                    .border_color(hx(p.border))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(MONO))
                            .text_color(hx(p.dim))
                            .whitespace_normal()
                            .child(format!(
                                "Send a line · BuffDeck agent do chat-send · {}",
                                if gate_open {
                                    "gate open"
                                } else {
                                    "gate closed until both Freebuff acks are on"
                                }
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .when(narrow, |d| d.flex_col())
                            .when(!narrow, |d| d.items_center())
                            .gap(px(SM))
                            .w_full()
                            .min_w_0()
                            .child(
                                div().flex_1().min_w_0().child(view.input_box(
                                    "avsend",
                                    &placeholder,
                                    window,
                                    cx,
                                )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SM))
                                    .flex_none()
                                    .child(
                                        one_btn(
                                            format!("drive-send-{gi}-{ri}"),
                                            "Send",
                                            p.accent,
                                            true,
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.agent_drive_send_to(&chat_name, cx);
                                        })),
                                    )
                                    .when(!send_draft.trim().is_empty(), |d| {
                                        d.child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(MONO))
                                                .text_color(hx(p.dim))
                                                .child("Enter sends"),
                                        )
                                    }),
                            ),
                    )
                    .child(help_line(if gate_open {
                        "Gate open: Send writes to BuffDeck's chat outbox; BuffDeck asks for one confirm token."
                    } else {
                        "Gate closed: Send reports BuffDeck's real refusal until freebuff_ack and freebuff_auto_ack are on (CONFIG → ACCOUNTS)."
                    })),
            );
        }

        // Stop: explicit confirm, real side-agent stop or honest refusal.
        let confirming = stop_confirm.as_deref() == Some(row.key.as_str());
        let key_stop = row.key.clone();
        let row_stop = row.clone();
        let key_cancel = row.key.clone();
        let mut stop_box = div()
            .flex()
            .flex_col()
            .gap(px(XS))
            .w_full()
            .min_w_0()
            .pt(px(XS))
            .border_t_1()
            .border_color(hx(p.border))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(p.dim))
                    .whitespace_normal()
                    .child(format!("Stop · {}", stop_hint(row))),
            );
        if confirming {
            stop_box = stop_box.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(SM))
                    .w_full()
                    .min_w_0()
                    .child(
                        div()
                            .font_family(FONT_UI)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(BODY))
                            .text_color(hx(p.text))
                            .whitespace_normal()
                            .child(format!("Stop {} now?", row.name)),
                    )
                    .child(
                        one_btn(format!("drive-stop-now-{gi}-{ri}"), "Stop now", p.bad, true)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.agent_drive_stop_row(&row_stop, cx);
                            })),
                    )
                    .child(
                        one_btn(
                            format!("drive-stop-cancel-{gi}-{ri}"),
                            "Cancel",
                            p.dim,
                            false,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.one.drive.stop_confirm.as_deref() == Some(key_cancel.as_str()) {
                                this.one.drive.stop_confirm = None;
                            }
                            cx.notify();
                        })),
                    ),
            );
        } else {
            stop_box = stop_box.child(
                one_btn(
                    format!("drive-stop-{gi}-{ri}"),
                    if row.stop_side_agent {
                        "Stop side agent…"
                    } else {
                        "Stop…"
                    },
                    if row.stop_side_agent { p.bad } else { p.dim },
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.one.drive.stop_confirm = Some(key_stop.clone());
                    this.one.drive.answer_to = None;
                    cx.notify();
                })),
            );
        }
        detail_body = detail_body.child(stop_box);

        if let Some(r) = result
            && (r.target == row.key || r.target == format!("send:{}", row.name))
        {
            let color = if r.ok { p.ok } else { p.bad };
            detail_body = detail_body.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(MONO))
                    .text_color(hx(color))
                    .whitespace_normal()
                    .child(r.line()),
            );
        }

        container = container.child(detail_body);
    }
    let _ = compact;
    container.into_any_element()
}
