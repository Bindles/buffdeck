//! Optional graphical CHAT view inside VISUAL OVERVIEW: a rich timeline of
//! the selected live chat plus a composer. Enter sends through the selected
//! mode; Alt+Enter / BYPASS sends ESC CR to skip any queue and run now.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, tab_account};
use crate::history::{TranscriptEntry, TranscriptRole};
use crate::log::bd_log;
use crate::plan::{PLAN_NOTICE, PlanMode, wrap_prompt};
use crate::snapshots::SnapshotState;
use crate::stats::shorten_path;
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_overview::VisualMode;
use crate::widgets::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatSendPlan {
    /// Hold the prompt in BuffDeck's own per-tab queue.
    BuffDeckQueue,
    /// Type the prompt and press Enter in the CLI (CLI native queue applies).
    CliNormal,
    /// Type the prompt and send ESC CR (Alt+Enter), skipping any queue.
    CliBypass,
}

pub fn chat_send_plan(queue_enabled: bool, bypass: bool) -> ChatSendPlan {
    if bypass {
        ChatSendPlan::CliBypass
    } else if queue_enabled {
        ChatSendPlan::BuffDeckQueue
    } else {
        ChatSendPlan::CliNormal
    }
}

fn clip(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str("\n…");
    out
}

fn stamp(ts_ms: i64) -> String {
    if ts_ms > 0 {
        fmt_clock(ts_ms)
    } else {
        String::new()
    }
}

impl AppView {
    /// The live chat tab the graphical CHAT view shows.
    pub fn visual_chat_tab(&self) -> Option<usize> {
        if let Some(tab) = self.visual_ui.selected_tab
            && tab < MAX_CHAT_TABS
            && self.live.get(tab).and_then(|l| l.as_ref()).is_some()
        {
            return Some(tab);
        }
        let active = self.active_tab_idx();
        if self.live.get(active).and_then(|l| l.as_ref()).is_some() {
            return Some(active);
        }
        (0..MAX_CHAT_TABS).find(|t| self.live.get(*t).and_then(|l| l.as_ref()).is_some())
    }

    /// Switch to VISUAL OVERVIEW's CHAT mode for one live tab.
    pub fn open_chat_view(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let tab = tab.min(MAX_CHAT_TABS - 1);
        self.account_last_tab[tab_account(tab)] = tab;
        self.active_tab = Some(tab);
        self.selected_tab_for_chat(tab);
        self.sync_plan_gate(tab);
        self.nav = Nav::Visual;
        self.bell_open = false;
        self.focus_input("chat", window, cx);
        cx.notify();
    }

    fn selected_tab_for_chat(&mut self, tab: usize) {
        self.visual_ui.selected_tab = Some(tab);
        self.visual_ui.mode = VisualMode::Chat;
        self.visual_ui.chat_seen_len = usize::MAX;
    }

    /// Set the BuffDeck PLAN build gate to match one chat's composer mode.
    pub fn sync_plan_gate(&mut self, slot: usize) {
        self.control
            .set_plan_block(self.plan_ui.mode(slot).is_plan());
    }

    /// Set the BuffDeck PLAN build gate from the chat that is visible now:
    /// the active DECK chat, or the shown VISUAL CHAT when CHAT mode is on.
    /// Any other screen, or no live chat, unlocks the gate.
    pub fn refresh_plan_gate(&mut self) {
        let slot = if self.nav == Nav::Deck {
            Some(self.active_tab_idx())
        } else if self.nav == Nav::Visual && self.visual_ui.mode == VisualMode::Chat {
            self.visual_chat_tab()
        } else {
            None
        };
        let plan_on = slot.is_some_and(|t| self.plan_ui.is_plan(t));
        self.control.set_plan_block(plan_on);
    }

    /// Switch one chat composer between PLAN and BUILD. The visible chat
    /// drives the BuffDeck build gate, so the gate follows its mode at once.
    pub fn set_plan_mode(&mut self, slot: usize, mode: PlanMode, cx: &mut Context<Self>) {
        self.plan_ui.set_mode(slot, mode);
        self.refresh_plan_gate();
        cx.notify();
    }

    /// Open VISUAL OVERVIEW in CHAT mode for the active live tab.
    pub fn open_chat_view_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.visual_chat_tab().or_else(|| {
            (0..MAX_CHAT_TABS).find(|t| self.sessions.get(*t).and_then(|s| s.as_ref()).is_some())
        }) {
            self.open_chat_view(tab, window, cx);
        } else {
            self.nav = Nav::Visual;
            self.visual_ui.mode = VisualMode::Chat;
            window.focus(&self.focus_root, cx);
            self.toast(
                "No live chat yet. Start a session from OVERVIEW or DECK.",
                pal().amber,
            );
            cx.notify();
        }
    }

    /// Composer Enter: send according to the current prompt mode.
    pub fn chat_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_send_input(false, Some(window), cx);
    }

    /// Composer Alt+Enter / BYPASS: send now and skip any queue.
    pub fn chat_bypass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chat_send_input(true, Some(window), cx);
    }

    /// Send the composer text without moving keyboard focus (debug tick hook).
    #[cfg(debug_assertions)]
    pub fn chat_send_deferred(&mut self, bypass: bool, cx: &mut Context<Self>) {
        self.chat_send_input(bypass, None, cx);
    }

    fn chat_send_input(
        &mut self,
        bypass: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let text = self.input_text("chat").trim().to_string();
        if text.is_empty() {
            return;
        }
        let Some(slot) = self.visual_chat_tab() else {
            self.toast(
                "No live chat. Start a session first (DECK or VISUAL → OVERVIEW).",
                pal().amber,
            );
            cx.notify();
            return;
        };
        self.account_last_tab[tab_account(slot)] = slot;
        self.active_tab = Some(slot);
        let alive = self
            .live
            .get(slot)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.session.alive());
        if !alive {
            self.toast(
                "This chat session has ended. Restart it before sending.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        let name = self.tab_name(slot);
        // PLAN mode adds the read-only instruction prefix to what is queued
        // or typed into the CLI; the stored queue text carries it too.
        let plan_on = self.plan_ui.is_plan(slot);
        let plan = chat_send_plan(
            self.settings.queue_enabled && !self.is_incognito(slot),
            bypass,
        );
        match plan {
            ChatSendPlan::BuffDeckQueue => {
                self.queue_editor_sync_tab(slot);
                let queued = if plan_on {
                    wrap_prompt(&text)
                } else {
                    text.clone()
                };
                match self.prompt_queues[slot].add(&queued) {
                    Ok(id) => {
                        let n = self.prompt_queues[slot].items.len();
                        let paused = self.prompt_queues[slot].paused;
                        let working = self
                            .live
                            .get(slot)
                            .and_then(|l| l.as_ref())
                            .is_some_and(|l| l.working && l.session.alive());
                        self.clear_input_sent("chat");
                        self.queue_ui.clear_armed = false;
                        self.save_queues();
                        let note = if paused {
                            format!(
                                "Queued prompt #{} in {} · {} waiting · queue is on hold.",
                                id, name, n
                            )
                        } else if working {
                            format!(
                                "Queued prompt #{} in {} · {} waiting · sends after this turn ends.",
                                id, name, n
                            )
                        } else {
                            format!("Queued prompt #{} in {} · {} waiting.", id, name, n)
                        };
                        self.toast(note, pal().cyan);
                    }
                    Err(e) => {
                        self.toast(e, pal().rose);
                    }
                }
            }
            ChatSendPlan::CliNormal | ChatSendPlan::CliBypass => {
                let Some(sess) = self.sessions[slot].clone() else {
                    self.toast("This chat session has ended.", pal().amber);
                    cx.notify();
                    return;
                };
                let now = now_ms();
                let out = if plan_on {
                    wrap_prompt(&text)
                } else {
                    text.clone()
                };
                // DP7: snapshot project files before the prompt reaches the CLI.
                self.snapshot_before_send(slot);
                sess.send_text(&out);
                if plan == ChatSendPlan::CliBypass {
                    // Alt+Enter in a terminal sends ESC then CR: the CLI bypasses
                    // its own prompt queue and runs this prompt now.
                    sess.write_bytes(b"\x1b\r");
                } else {
                    sess.write_bytes(b"\r");
                }
                if let Some(l) = self.live[slot].as_mut() {
                    l.last_activity_at = now;
                    l.last_inject_at = now;
                }
                self.clear_input_sent("chat");
                let note = if plan_on {
                    format!("Sent to {} · PLAN prompt (read-only prefix).", name)
                } else {
                    match plan {
                        ChatSendPlan::CliBypass => {
                            format!("Sent to {} now (bypass · Alt+Enter).", name)
                        }
                        _ => format!("Sent to {}.", name),
                    }
                };
                self.toast(note, pal().cyan);
            }
        }
        if let Some(window) = window {
            self.focus_input("chat", window, cx);
        }
        cx.notify();
    }

    /// Capture a capped project snapshot for the chat tab before a prompt is
    /// typed into its CLI. Never blocks or fails the send.
    pub fn snapshot_before_send(&mut self, tab: usize) {
        if tab >= MAX_CHAT_TABS || self.is_incognito(tab) {
            return;
        }
        let has_active = self
            .snapshot_ui
            .get(tab)
            .and_then(|u| u.active_id.as_ref())
            .is_some();
        let working = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .is_some_and(|l| l.working && l.session.alive());
        match crate::snapshots::send_snapshot_action(has_active, working) {
            // A follow-up prompt typed while the turn is still running joins
            // the active turn; keep its baseline so UNDO TURN covers it all.
            crate::snapshots::SendSnapshotAction::KeepActive => return,
            // If a previous turn ended without an observed working→idle edge,
            // finalize its snapshot before starting a new one.
            crate::snapshots::SendSnapshotAction::FinalizeThenCapture => {
                let prev = self
                    .snapshot_ui
                    .get_mut(tab)
                    .and_then(|u| u.active_id.take());
                if let Some(prev) = prev {
                    self.finish_turn_snapshot(tab, &prev);
                }
            }
            crate::snapshots::SendSnapshotAction::Capture => {}
        }
        let cwd = self
            .live
            .get(tab)
            .and_then(|l| l.as_ref())
            .map(|l| l.cwd.trim().to_string())
            .unwrap_or_default();
        if cwd.is_empty() {
            return;
        }
        match crate::snapshots::capture(&cwd) {
            Ok(Some(rep)) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot active: id={} baseline={} bytes={} tab={}",
                    rep.id,
                    rep.baseline_count,
                    rep.baseline_bytes,
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.active_id = Some(rep.id);
                    ui.last = None;
                    ui.note.clear();
                }
            }
            Ok(None) => {}
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot skipped: tab={} err={}",
                    tab,
                    one_line(&e, 100)
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Snapshot skipped: {}", one_line(&e, 90));
                }
            }
        }
    }

    /// Finalize the active turn snapshot for a tab once its turn ends.
    pub fn finalize_turn_snapshot(&mut self, tab: usize) {
        let id = self
            .snapshot_ui
            .get_mut(tab)
            .and_then(|u| u.active_id.take());
        if let Some(id) = id {
            self.finish_turn_snapshot(tab, &id);
        }
    }

    fn finish_turn_snapshot(&mut self, tab: usize, id: &str) {
        match crate::snapshots::finalize_snapshot(id) {
            Ok(rep) => {
                let files = rep
                    .changed
                    .iter()
                    .take(12)
                    .map(|c| format!("{}:{}", c.kind, c.path))
                    .collect::<Vec<_>>()
                    .join(",");
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot finalized: id={} changed={} skipped={} files={} tab={}",
                    rep.id,
                    rep.changed.len(),
                    rep.skipped.len(),
                    files,
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.last = Some(rep);
                    ui.note.clear();
                }
            }
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot finalize failed: id={} err={} tab={}",
                    id,
                    one_line(&e, 100),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Snapshot finalize failed: {}", one_line(&e, 90));
                }
            }
        }
    }

    /// UNDO TURN for one tab: restore files only when they still match the
    /// turn's result; skipped/failed files are reported, never forced.
    pub fn chat_undo_turn_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(last) = self.snapshot_ui.get(tab).and_then(|u| u.last.clone()) else {
            self.toast("No turn snapshot to undo.", pal().muted);
            cx.notify();
            return;
        };
        if last.state == SnapshotState::Undone {
            self.toast("This turn was already undone.", pal().muted);
            cx.notify();
            return;
        }
        if last.state != SnapshotState::Completed {
            self.toast(
                "The turn snapshot is still active. Wait for the turn to end.",
                pal().amber,
            );
            cx.notify();
            return;
        }
        if last.changed.is_empty() {
            self.toast("The last turn changed no project files.", pal().muted);
            cx.notify();
            return;
        }
        match crate::snapshots::undo_snapshot(&last.id) {
            Ok(rep) => {
                let restored = rep.restored.len();
                let skipped = rep.skipped.len();
                let failed = rep.failed.len();
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot undone: id={} restored={} skipped={} failed={} restored_files={} skipped_files={} failed_files={} tab={}",
                    rep.id,
                    restored,
                    skipped,
                    failed,
                    rep.restored
                        .iter()
                        .take(12)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(","),
                    rep.skipped
                        .iter()
                        .take(8)
                        .map(|s| format!("{}:{}", s.path, s.reason))
                        .collect::<Vec<_>>()
                        .join(","),
                    rep.failed
                        .iter()
                        .take(8)
                        .map(|s| format!("{}:{}", s.path, s.reason))
                        .collect::<Vec<_>>()
                        .join(","),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.last = Some(rep.report.clone());
                    ui.note = if failed > 0 {
                        format!(
                            "Undo incomplete: {} restored, {} skipped, {} failed.",
                            restored, skipped, failed
                        )
                    } else if skipped > 0 {
                        format!(
                            "Restored {} file(s). {} file(s) changed since the turn and stayed as they are.",
                            restored, skipped
                        )
                    } else {
                        format!("Restored {} file(s) from the turn snapshot.", restored)
                    };
                }
                let msg = if failed > 0 {
                    format!(
                        "Undo incomplete: {} restored, {} skipped, {} failed.",
                        restored, skipped, failed
                    )
                } else if skipped > 0 {
                    format!(
                        "Undid {} file(s); {} skipped because they changed since the turn.",
                        restored, skipped
                    )
                } else {
                    format!("Undid the turn: restored {} file(s).", restored)
                };
                self.toast(msg, if failed > 0 { pal().rose } else { pal().lime });
            }
            Err(e) => {
                bd_log!(
                    info,
                    "snapshots",
                    "turn snapshot undo failed: id={} err={} tab={}",
                    last.id,
                    one_line(&e, 100),
                    tab
                );
                if let Some(ui) = self.snapshot_ui.get_mut(tab) {
                    ui.note = format!("Undo failed: {}", one_line(&e, 90));
                }
                self.toast(format!("Undo failed: {}", one_line(&e, 90)), pal().rose);
            }
        }
        cx.notify();
    }

    fn render_turn_snapshot_panel(&self, tab: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(ui) = self.snapshot_ui.get(tab) else {
            return div().into_any_element();
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .p(px(10.))
            .rounded(px(12.))
            .bg(hxa(p.panel, 0.72))
            .border_1()
            .border_color(hxa(p.cyan, 0.28))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(section_label("TURN SNAPSHOT", p.cyan)),
            );
        if ui.active_id.is_some() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child("Project files saved before the prompt. Changed files appear when the turn ends."),
            );
        }
        if let Some(last) = &ui.last {
            let head = div().flex().items_center().gap_2().w_full().flex_wrap();
            let head = if last.state == SnapshotState::Undone {
                head.child(pill("UNDONE", p.lime, 0.14, p.lime))
            } else if last.changed.is_empty() {
                head.child(pill("NO FILE CHANGES", p.muted, 0.08, p.muted))
            } else {
                head.child(pill(
                    format!("{} CHANGED", last.changed.len()),
                    p.amber,
                    0.14,
                    p.amber,
                ))
            };
            col = col.child(head);
            for c in last.changed.iter().take(10) {
                let (tag, color) = match c.kind.as_str() {
                    "modified" => ("M", p.amber),
                    "created" => ("A", p.lime),
                    "deleted" => ("D", p.rose),
                    _ => ("?", p.muted),
                };
                col = col.child(
                    div()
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
                                .text_size(px(10.))
                                .text_color(hx(p.text_soft))
                                .truncate()
                                .child(c.path.clone()),
                        )
                        .child(pill(tag, color, 0.12, color)),
                );
            }
            if last.changed.len() > 10 {
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.muted))
                        .child(format!("… +{} more", last.changed.len() - 10)),
                );
            }
            if !last.skipped.is_empty() {
                let names = last
                    .skipped
                    .iter()
                    .take(4)
                    .map(|s| format!("{} ({})", s.path, s.reason))
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("SKIPPED: {}", names)),
                );
            }
            if !last.undo_skipped.is_empty() {
                let names = last
                    .undo_skipped
                    .iter()
                    .take(6)
                    .map(|s| s.path.clone())
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.amber))
                        .whitespace_normal()
                        .child(format!("LEFT ALONE (changed since the turn): {}", names)),
                );
            }
            if !last.undo_failed.is_empty() {
                let names = last
                    .undo_failed
                    .iter()
                    .take(6)
                    .map(|s| format!("{} ({})", s.path, s.reason))
                    .collect::<Vec<_>>()
                    .join(", ");
                col = col.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(p.rose))
                        .whitespace_normal()
                        .child(format!("UNDO FAILED: {}", names)),
                );
            }
            if last.state == SnapshotState::Completed && !last.changed.is_empty() {
                col = col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .flex_wrap()
                        .pt(px(2.))
                        .child(
                            button_base("chat-undo-turn", "UNDO TURN", p.amber, true).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.chat_undo_turn_tab(tab, cx);
                                }),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.))
                                .font_family(FONT_MONO)
                                .text_size(px(9.5))
                                .text_color(hx(p.muted))
                                .whitespace_normal()
                                .child("Restores files only when they still match the turn's result. Skipped files stay as they are."),
                        ),
                );
            }
        }
        if !ui.note.is_empty() {
            col = col.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.5))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child(ui.note.clone()),
            );
        }
        col.into_any_element()
    }

    pub fn render_chat_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        let Some(tab) = self.visual_chat_tab() else {
            // No live chat on screen: there is no PLAN switch to turn off, so
            // the BuffDeck build gate must not stay locked.
            self.control.set_plan_block(false);
            return self.render_chat_empty(window, cx);
        };
        // The composer's PLAN mode is the BuffDeck build gate for the chat on
        // screen. Sync the atomic flag on every render so tab switches from
        // any path (tick, close, shortcut) keep the gate in step.
        let plan_on = self.plan_ui.is_plan(tab);
        self.control.set_plan_block(plan_on);
        let accent = accent_for_slot(tab_account(tab));
        let name = self.tab_name(tab);
        let (alive, working, working_since, model, effort, cwd, tokens, pct, chat_title, tool) = {
            let l = self.live[tab].as_ref();
            (
                l.map(|l| l.session.alive()).unwrap_or(false),
                l.map(|l| l.working && l.session.alive()).unwrap_or(false),
                l.map(|l| l.working_since).unwrap_or(0),
                l.and_then(|l| l.model.clone()),
                l.and_then(|l| l.effort.clone()),
                l.map(|l| l.cwd.clone()).unwrap_or_default(),
                l.and_then(|l| {
                    l.context_tokens
                        .or_else(|| l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0))
                }),
                l.and_then(|l| {
                    l.context_percent.or_else(|| {
                        l.context_tokens
                            .or_else(|| {
                                l.chat.as_ref().map(|c| c.context_tokens).filter(|t| *t > 0)
                            })
                            .map(|t| (t as f32 / 128_000.0 * 100.0).clamp(0.0, 100.0))
                    })
                }),
                l.and_then(|l| {
                    l.chat_title
                        .clone()
                        .or_else(|| l.chat.as_ref().map(|c| c.title.clone()))
                })
                .unwrap_or_default(),
                l.and_then(|l| {
                    l.chat.as_ref().and_then(|c| {
                        c.active_tool
                            .clone()
                            .or_else(|| c.tools.first().map(|t| t.0.clone()))
                    })
                }),
            )
        };
        let transcript_len = self.live[tab]
            .as_ref()
            .and_then(|l| l.chat.as_ref())
            .map(|c| c.transcript.len())
            .unwrap_or(0);
        if self.visual_ui.chat_seen_len != transcript_len
            || self.visual_ui.chat_seen_working != working
        {
            self.visual_ui.chat_seen_len = transcript_len;
            self.visual_ui.chat_seen_working = working;
            self.visual_ui.chat_scroll.scroll_to_bottom();
        }

        let status_color = if !alive {
            p.rose
        } else if working {
            p.lime
        } else {
            accent
        };
        let status_text = if !alive {
            "SESSION ENDED".to_string()
        } else if working {
            format!(
                "WORKING · {}",
                fmt_elapsed((now_ms() - working_since).max(0))
            )
        } else {
            "IDLE · READY FOR A PROMPT".to_string()
        };
        let model_txt = match (&model, &effort) {
            (Some(m), Some(e)) => format!("{} · {}", m, e),
            (Some(m), None) => m.clone(),
            _ => "model not parsed yet".to_string(),
        };

        // Tab chips for switching the focused chat without leaving CHAT mode.
        let mut chips: Vec<AnyElement> = Vec::new();
        for t in 0..MAX_CHAT_TABS {
            if self.live.get(t).and_then(|l| l.as_ref()).is_none() {
                continue;
            }
            let t_accent = accent_for_slot(tab_account(t));
            let t_live = self.live[t].as_ref();
            let t_working = t_live.is_some_and(|l| l.working && l.session.alive());
            let t_alive = t_live.is_some_and(|l| l.session.alive());
            let t_sel = t == tab;
            let t_name = self.tab_name(t);
            let t_title = self.tab_title(t);
            let t_q = self
                .prompt_queues
                .get(t)
                .map(|q| q.items.len())
                .unwrap_or(0);
            let mut chip = div()
                .id(format!("chat-tab-{}", t))
                .h(px(28.))
                .px(px(9.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .gap_1()
                .flex_none()
                .cursor_pointer()
                .border_1()
                .when(t_sel, |el| {
                    el.bg(linear_gradient(
                        120.,
                        linear_color_stop(hsa(t_accent, 0.22), 0.),
                        linear_color_stop(hsa(p.violet, 0.12), 1.),
                    ))
                    .border_color(hxa(t_accent, 0.65))
                })
                .when(!t_sel, |el| {
                    el.bg(hx(p.panel))
                        .border_color(hx(p.border))
                        .hover(|s| s.bg(hx(p.panel_hi)).border_color(hxa(t_accent, 0.4)))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.active_tab = Some(t);
                    this.account_last_tab[tab_account(t)] = t;
                    this.visual_ui.selected_tab = Some(t);
                    this.visual_ui.mode = VisualMode::Chat;
                    this.visual_ui.chat_seen_len = usize::MAX;
                    this.sync_plan_gate(t);
                    this.focus_input("chat", window, cx);
                    cx.notify();
                }))
                .child(dot(
                    if !t_alive {
                        p.rose
                    } else if t_working {
                        p.lime
                    } else {
                        t_accent
                    },
                    t_working,
                ))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .font_weight(if t_sel {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_size(px(10.))
                        .text_color(hx(if t_sel { p.text } else { p.text_soft }))
                        .child(format!("{} · {}", t_name, one_line(&t_title, 18))),
                );
            if t_q > 0 {
                chip = chip.child(pill(format!("Q{}", t_q), p.amber, 0.14, p.amber));
            }
            chips.push(chip.into_any_element());
        }

        // Chat top bar: switching chips + session details + quick buttons.
        let top_bar = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(accent, if working { 0.14 } else { 0.06 }), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, if working { 0.55 } else { 0.3 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .children(chips),
                    )
                    .child(
                        button_base("chat-open-deck", "OPEN DECK", accent, false).on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.activate_tab(tab, window, cx);
                            }),
                        ),
                    )
                    .child(
                        button_base("chat-open-prompts", "PROMPTS", p.amber, false).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                                this.nav = Nav::Prompts;
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .flex_wrap()
                    .child(dot(status_color, working))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(12.))
                            .text_color(hx(status_color))
                            .child(format!("{} · {}", name, status_text)),
                    )
                    .child(pill(one_line(&model_txt, 32), p.cyan, 0.08, p.cyan))
                    .when(plan_on, |el| {
                        el.child(pill("PLAN · READ-ONLY", p.amber, 0.16, p.amber))
                    })
                    .when_some(
                        (!chat_title.trim().is_empty() && chat_title != "New chat")
                            .then(|| chat_title.clone()),
                        |el, t| {
                            el.child(
                                div()
                                    .font_family(FONT_MONO)
                                    .text_size(px(10.))
                                    .text_color(hx(p.text_soft))
                                    .truncate()
                                    .child(one_line(&t, 46)),
                            )
                        },
                    )
                    .child(div().flex_1())
                    .when_some(tool.clone(), |el, t| {
                        el.child(pill(
                            format!("TOOL {}", one_line(&t, 24)),
                            p.violet,
                            0.1,
                            p.violet,
                        ))
                    })
                    .when_some(tokens, |el, t| {
                        let label = match pct {
                            Some(pc) => format!("CTX {} · {:.0}%", fmt_k(t), pc),
                            None => format!("CTX {}", fmt_k(t)),
                        };
                        el.child(pill(label, p.lime, 0.08, p.lime))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(icon(IconName::FolderOpen, p.muted, 11.))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .truncate()
                            .child(shorten_path(&cwd)),
                    )
                    .when_some(pct, |el, pc| {
                        el.child(div().w(px(120.)).flex_none().child(progress(
                            pc / 100.0,
                            if pc < 50.0 {
                                p.lime
                            } else if pc < 78.0 {
                                p.amber
                            } else {
                                p.rose
                            },
                            5.,
                        )))
                    }),
            );

        // Timeline: user prompts as accent bubbles, agent replies as rich cards.
        let timeline = {
            let live_ref = self.live[tab].as_ref();
            let chat_ref = live_ref.and_then(|l| l.chat.as_ref());
            let transcript: &[TranscriptEntry] =
                chat_ref.map(|c| c.transcript.as_slice()).unwrap_or(&[]);
            let mut scroll = div()
                .id("visual-chat-scroll")
                .track_scroll(&self.visual_ui.chat_scroll)
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_3()
                .p(px(14.))
                .rounded(px(16.))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(hsa(p.panel, 0.85), 0.),
                    linear_color_stop(hsa(p.term_bg, 1.0), 1.),
                ))
                .border_1()
                .border_color(hxa(accent, 0.2));

            if transcript.is_empty() {
                scroll = scroll.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .w_full()
                        .py(px(44.))
                        .child(icon(IconName::Sparkles, accent, 22.))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(13.))
                                .text_color(hx(p.text))
                                .child(if working {
                                    "WAITING FOR THE FIRST REPLY…"
                                } else {
                                    "NO MESSAGES YET"
                                }),
                        )
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.muted))
                                .text_center()
                                .max_w(px(440.))
                                .whitespace_normal()
                                .child(if working {
                                    "The agent is working. The transcript appears here as soon as the CLI writes it."
                                } else {
                                    "Type a prompt below to start this chat. Your prompts, thinking, tool calls, and replies appear here as they happen."
                                }),
                        ),
                );
            }

            for (idx, entry) in transcript.iter().enumerate() {
                match entry.role {
                    TranscriptRole::User => {
                        let when = stamp(entry.timestamp_ms);
                        scroll = scroll.child(
                            div().w_full().flex().justify_end().child(
                                div()
                                    .max_w(relative(0.86))
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .p(px(12.))
                                    .rounded(px(16.))
                                    .bg(linear_gradient(
                                        135.,
                                        linear_color_stop(hsa(accent, 0.22), 0.),
                                        linear_color_stop(hsa(p.violet, 0.12), 1.),
                                    ))
                                    .border_1()
                                    .border_color(hxa(accent, 0.55))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .font_family(FONT_MONO)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(10.))
                                                    .text_color(hx(accent))
                                                    .child("YOU"),
                                            )
                                            .when(!when.is_empty(), |el| {
                                                el.child(
                                                    div()
                                                        .font_family(FONT_MONO)
                                                        .text_size(px(10.))
                                                        .text_color(hx(p.muted))
                                                        .child(when),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .font_family(FONT_UI)
                                            .text_size(px(12.5))
                                            .line_height(px(18.))
                                            .text_color(hx(p.text))
                                            .whitespace_normal()
                                            .child(entry.text.clone()),
                                    ),
                            ),
                        );
                    }
                    TranscriptRole::Assistant => {
                        let when = stamp(entry.timestamp_ms);
                        let mut card = div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p(px(14.))
                            .rounded(px(16.))
                            .bg(linear_gradient(
                                150.,
                                linear_color_stop(hsa(p.panel, 1.0), 0.),
                                linear_color_stop(hsa(accent, 0.07), 1.),
                            ))
                            .border_1()
                            .border_color(if entry.complete {
                                hxa(accent, 0.28)
                            } else {
                                hxa(p.lime, 0.55)
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .w_full()
                                    .flex_wrap()
                                    .child(icon(IconName::Sparkles, accent, 12.))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(10.))
                                            .text_color(hx(accent))
                                            .child("AGENT"),
                                    )
                                    .when(!when.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .font_family(FONT_MONO)
                                                .text_size(px(10.))
                                                .text_color(hx(p.muted))
                                                .child(when),
                                        )
                                    })
                                    .child(pill(
                                        if entry.complete {
                                            "COMPLETE".to_string()
                                        } else {
                                            "STREAMING".to_string()
                                        },
                                        if entry.complete { p.muted } else { p.lime },
                                        0.1,
                                        if entry.complete { p.muted } else { p.lime },
                                    ))
                                    .when(entry.credits > 0.0, |el| {
                                        el.child(pill(
                                            format!("{:.2} cr", entry.credits),
                                            p.amber,
                                            0.08,
                                            p.amber,
                                        ))
                                    })
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .text_color(hx(p.faint))
                                            .child(format!("#{}", idx + 1)),
                                    ),
                            );
                        if !entry.tools.is_empty() {
                            let mut tool_row =
                                div().flex().items_center().flex_wrap().gap_1().w_full();
                            for t in &entry.tools {
                                tool_row = tool_row.child(pill(
                                    format!("TOOL {}", t),
                                    p.violet,
                                    0.08,
                                    p.violet,
                                ));
                            }
                            card = card.child(tool_row);
                        }
                        if !entry.reasoning.trim().is_empty() {
                            card = card.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .w_full()
                                    .p(px(10.))
                                    .rounded(px(10.))
                                    .bg(linear_gradient(
                                        120.,
                                        linear_color_stop(hsa(p.violet, 0.12), 0.),
                                        linear_color_stop(hsa(p.blue, 0.05), 1.),
                                    ))
                                    .border_1()
                                    .border_color(hxa(p.violet, 0.28))
                                    .child(section_label("THINKING", p.violet))
                                    .child(
                                        div()
                                            .font_family(FONT_MONO)
                                            .text_size(px(10.))
                                            .line_height(px(14.))
                                            .text_color(hx(p.muted))
                                            .whitespace_normal()
                                            .child(clip(&entry.reasoning, 1800)),
                                    ),
                            );
                        }
                        if entry.text.trim().is_empty() {
                            if entry.complete {
                                card = card.child(
                                    div()
                                        .font_family(FONT_MONO)
                                        .text_size(px(10.))
                                        .text_color(hx(p.faint))
                                        .child("(no text reply)"),
                                );
                            }
                        } else {
                            card = card.child(
                                div()
                                    .font_family(FONT_UI)
                                    .text_size(px(12.5))
                                    .line_height(px(18.))
                                    .text_color(hx(p.text))
                                    .whitespace_normal()
                                    .child(entry.text.clone()),
                            );
                        }
                        scroll = scroll.child(card);
                    }
                }
            }

            if working {
                let mut line = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .p(px(10.))
                    .rounded(px(12.))
                    .bg(linear_gradient(
                        120.,
                        linear_color_stop(hsa(p.lime, 0.12), 0.),
                        linear_color_stop(hsa(p.cyan, 0.04), 1.),
                    ))
                    .border_1()
                    .border_color(hxa(p.lime, 0.35))
                    .child(dot(p.lime, true))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(10.))
                            .text_color(hx(p.lime))
                            .child(format!(
                                "WORKING · {}",
                                fmt_elapsed((now_ms() - working_since).max(0))
                            )),
                    );
                if let Some(t) = &tool {
                    line = line.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.text_soft))
                            .child(format!("last tool: {}", t)),
                    );
                }
                scroll = scroll.child(line);
            }
            scroll
        };

        // BuffDeck queue preview (if this tab has held prompts).
        let (q_items, q_paused, q_count): (Vec<String>, bool, usize) = self
            .prompt_queues
            .get(tab)
            .map(|q| {
                (
                    q.items.iter().take(4).map(|i| i.text.clone()).collect(),
                    q.paused,
                    q.items.len(),
                )
            })
            .unwrap_or_default();
        let queue_strip = if q_count > 0 || q_paused {
            let mut qcol = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .p(px(11.))
                .rounded(px(12.))
                .bg(linear_gradient(
                    120.,
                    linear_color_stop(hsa(p.amber, 0.12), 0.),
                    linear_color_stop(hsa(p.card, 0.4), 1.),
                ))
                .border_1()
                .border_color(hxa(p.amber, 0.35))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.))
                                .text_color(hx(p.amber))
                                .child(format!(
                                    "QUEUED HERE · {}{}",
                                    q_count,
                                    if q_paused { " · ON HOLD" } else { "" }
                                )),
                        )
                        .child(div().flex_1())
                        .child(
                            button_base("chat-manage-prompts", "MANAGE IN PROMPTS", p.amber, false)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompts_ui.selected = Some(crate::prompts::tab_key(tab));
                                    this.nav = Nav::Prompts;
                                    cx.notify();
                                })),
                        ),
                );
            for (i, text) in q_items.iter().enumerate() {
                qcol = qcol.child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.text_soft))
                        .truncate()
                        .child(format!("{}. {}", i + 1, one_line(text, 110))),
                );
            }
            Some(qcol)
        } else {
            None
        };

        // Composer.
        let queue_on = self.settings.queue_enabled;
        let send_label = match (queue_on, plan_on) {
            (true, true) => "QUEUE PLAN",
            (true, false) => "ADD TO QUEUE",
            (false, true) => "SEND PLAN",
            (false, false) => "SEND",
        };
        let placeholder = if plan_on {
            "PLAN MODE · ask for a plan or analysis (read-only prompt prefix added)…"
        } else if queue_on {
            "Type a prompt… Enter adds to the BuffDeck queue · Alt+Enter sends now"
        } else {
            "Type a prompt… Enter sends · Alt+Enter bypasses the CLI queue while a task runs"
        };
        let mut composer = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p(px(12.))
            .rounded(px(14.))
            .bg(linear_gradient(
                135.,
                linear_color_stop(hsa(p.panel, 1.0), 0.),
                linear_color_stop(hsa(accent, 0.08), 1.),
            ))
            .border_1()
            .border_color(hxa(accent, 0.4));
        if alive {
            // PLAN / BUILD switch: the mode is per chat and the visible chat
            // drives the BuffDeck build gate in Control.
            let mode_row = div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .flex_wrap()
                .child(section_label("MODE", p.muted))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(
                            button_base("plan-mode-plan", PlanMode::Plan.label(), p.amber, plan_on)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_plan_mode(tab, PlanMode::Plan, cx);
                                    this.focus_input("chat", window, cx);
                                })),
                        )
                        .child(
                            button_base(
                                "plan-mode-build",
                                PlanMode::Build.label(),
                                p.lime,
                                !plan_on,
                            )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.set_plan_mode(tab, PlanMode::Build, cx);
                                    this.focus_input("chat", window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(150.))
                        .font_family(FONT_MONO)
                        .text_size(px(9.5))
                        .text_color(hx(if plan_on { p.amber } else { p.muted }))
                        .whitespace_normal()
                        .child(if plan_on {
                            "Read-only prompt prefix on; BuffDeck build writes and verify runs are blocked."
                        } else {
                            "Prompts go as typed; BuffDeck build writes and verify runs are allowed."
                        }),
                );
            composer = composer
                .child(mode_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div().flex_1().min_w_0().child(self.input_box(
                                "chat",
                                placeholder,
                                window,
                                cx,
                            )),
                        )
                        .child(
                            button_base("chat-send", send_label, accent, true).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.chat_submit(window, cx);
                                }),
                            ),
                        )
                        .child(
                            button_base("chat-bypass", "BYPASS · ALT+ENTER", p.cyan, false)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.chat_bypass(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_size(px(10.))
                        .text_color(hx(p.muted))
                        .whitespace_normal()
                        .child(if queue_on {
                            "BuffDeck queue is ON: ADD TO QUEUE holds the prompt here and sends it after the current turn ends. BYPASS types it into the CLI now (Alt+Enter) and skips the queue."
                        } else {
                            "Enter sends straight to the CLI. If a task is mid-turn, the CLI queues it natively; Alt+Enter (BYPASS) sends the prompt to run right away."
                        }),
                )
                .when(plan_on, |el| {
                    el.child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(9.5))
                            .text_color(hx(p.amber))
                            .whitespace_normal()
                            .child(PLAN_NOTICE),
                    )
                });
        } else {
            let restart = button_base("chat-restart", "RESTART SESSION", accent, true);
            composer = composer
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(dot(p.rose, false))
                        .child(
                            div()
                                .flex_1()
                                .font_family(FONT_MONO)
                                .text_size(px(10.))
                                .text_color(hx(p.rose))
                                .whitespace_normal()
                                .child("This session has ended. Restart it to continue in CHAT mode, or open DECK to start a different chat."),
                        )
                        .child(restart.on_click(cx.listener(move |this, _, window, cx| {
                            if this.sessions[tab].is_some() || this.live[tab].is_some() {
                                this.close_session_keep_queue(tab, cx);
                            }
                            this.active_tab = Some(tab);
                            this.account_last_tab[tab_account(tab)] = tab;
                            this.start_session(tab, None, window, cx);
                            this.nav = Nav::Visual;
                            this.visual_ui.mode = VisualMode::Chat;
                            this.visual_ui.selected_tab = Some(tab);
                            this.focus_input("chat", window, cx);
                        }))),
                );
        }

        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .gap_2()
            .child(top_bar);
        if let Some(strip) = queue_strip {
            body = body.child(strip);
        }
        let show_snapshot = self
            .snapshot_ui
            .get(tab)
            .is_some_and(|u| u.active_id.is_some() || u.last.is_some() || !u.note.is_empty());
        if show_snapshot {
            body = body.child(self.render_turn_snapshot_panel(tab, cx));
        }
        body.child(timeline).child(composer).into_any_element()
    }

    fn render_chat_empty(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = pal();
        div()
            .id("chat-empty")
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(px(16.))
            .bg(linear_gradient(
                160.,
                linear_color_stop(hsa(p.panel, 0.9), 0.),
                linear_color_stop(hsa(p.term_bg, 1.0), 1.),
            ))
            .border_1()
            .border_color(hxa(p.cyan, 0.25))
            .child(icon(IconName::MessageSquare, p.cyan, 26.))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.))
                    .text_color(hx(p.text))
                    .child("NO LIVE CHAT TO SHOW"),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.muted))
                    .text_center()
                    .max_w(px(440.))
                    .whitespace_normal()
                    .child("Start a terminal session in VISUAL OVERVIEW or DECK. This graphical CHAT view replaces the terminal with a readable timeline, thinking blocks, tool calls, and a prompt box."),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button_base("chat-empty-overview", "BACK TO OVERVIEW", p.cyan, true)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.visual_ui.mode = VisualMode::Overview;
                                cx.notify();
                            })),
                    )
                    .child(
                        button_base("chat-empty-deck", "OPEN DECK", p.muted, false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.nav = Nav::Deck;
                                window.focus(&this.focus_root, cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatSendPlan, chat_send_plan};

    #[test]
    fn send_plan_respects_bypass_and_queue_mode() {
        assert_eq!(chat_send_plan(false, false), ChatSendPlan::CliNormal);
        assert_eq!(chat_send_plan(true, false), ChatSendPlan::BuffDeckQueue);
        // Alt+Enter / BYPASS skips both modes and goes straight to the CLI.
        assert_eq!(chat_send_plan(false, true), ChatSendPlan::CliBypass);
        assert_eq!(chat_send_plan(true, true), ChatSendPlan::CliBypass);
    }
}
