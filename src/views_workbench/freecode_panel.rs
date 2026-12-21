//! WORKBENCH freecode card (CORE-9): real freecode CLI in a PTY for automatic
//! sends and handoff, plus the queue view and terminal snapshot.

use super::*;
use crate::freecode_pty::{self, FcMode, FcRun, FreecodeJob};

/// Snapshot rows shown in the freecode terminal pane.
const FC_TERM_ROWS: usize = 16;
/// Recent jobs shown in the card.
const FC_JOB_ROWS: usize = 4;

fn job_color(status: &str) -> u32 {
    let p = pal();
    match status.trim() {
        "pending" | "sending" => p.amber,
        "sent" | "loaded" => p.lime,
        "error" => p.rose,
        _ => p.muted,
    }
}

impl AppView {
    /// Finish every pending freecode job with `note` and record the error.
    fn fc_fail_pending(&mut self, jobs: &[FreecodeJob], note: &str, now: i64) -> bool {
        let mut changed = false;
        for job in jobs {
            if matches!(freecode_pty::finish(&job.id, "error", note, now), Ok(true)) {
                changed = true;
            }
        }
        if self.wb_ui.fc_error != note {
            self.wb_ui.fc_error = note.to_string();
            changed = true;
        }
        if let Some(job) = jobs.first()
            && changed
        {
            self.toast(format!("freecode job {}: {}", job.id, note), pal().amber);
        }
        self.wb_ui.fc_pending = freecode_pty::pending_count();
        changed
    }

    /// Tick hook: deliver queued freecode jobs into the real interactive CLI
    /// PTY. One job per tick, with a startup grace, a draw wait, and 1.8 s
    /// pacing. Never runs when the CLI is missing or not signed in.
    pub fn deliver_freecode_jobs(&mut self, now: i64, cx: &mut Context<Self>) -> bool {
        let idle = self.wb_ui.fc_pending == 0 && self.wb_ui.fc_session.is_none();
        if now.saturating_sub(self.wb_ui.fc_checked_ms) < 250 && idle {
            return false;
        }
        self.wb_ui.fc_checked_ms = now;
        let mut changed = false;
        if let Some(run) = self.wb_ui.fc_session.as_mut() {
            let alive = run.session.alive();
            let bytes = run.session.bytes_since();
            if bytes != run.last_bytes || alive != run.was_alive {
                run.last_bytes = bytes;
                run.was_alive = alive;
                run.snapshot = run.session.snapshot(false);
                changed = true;
            }
        }
        let jobs = freecode_pty::pending();
        if jobs.len() != self.wb_ui.fc_pending {
            self.wb_ui.fc_pending = jobs.len();
            changed = true;
        }
        if jobs.is_empty() {
            return changed;
        }
        let Some(bin) = crate::freecode::cli_path() else {
            let note = "freecode CLI not found on PATH (the Desktop app alone cannot take sends)";
            changed |= self.fc_fail_pending(&jobs, note, now);
            return changed;
        };
        let accounts = crate::freecode::read_freecode_accounts();
        let cli_signed = accounts.cli.iter().any(|a| a.logged_in);
        if !cli_signed {
            let note = "freecode CLI is not signed in on this PC (run freecode login)";
            changed |= self.fc_fail_pending(&jobs, note, now);
            return changed;
        }
        let alive = self
            .wb_ui
            .fc_session
            .as_ref()
            .is_some_and(|r| r.session.alive());
        if !alive {
            let cwd = jobs
                .iter()
                .find_map(|j| {
                    let c = j.cwd.trim();
                    (!c.is_empty() && Path::new(c).is_dir()).then(|| c.to_string())
                })
                .unwrap_or_else(|| self.wb_provider_cwd());
            match PtySession::spawn_program(&bin, &[], &[], &cwd, WB_ROWS, WB_COLS) {
                Ok(session) => {
                    crate::log::log_line(
                        crate::log::Level::Info,
                        "freecode",
                        &format!("spawned freecode CLI PTY in {}", one_line(&cwd, 120)),
                    );
                    self.wb_ui.fc_session = Some(FcRun {
                        session,
                        snapshot: Arc::new(ScreenSnapshot::default()),
                        last_bytes: u64::MAX,
                        started_at_ms: now,
                        cwd,
                        was_alive: true,
                    });
                    self.wb_ui.fc_error.clear();
                    changed = true;
                }
                Err(e) => {
                    let note = format!("could not start the freecode CLI: {}", one_line(&e, 140));
                    changed |= self.fc_fail_pending(&jobs, &note, now);
                    return changed;
                }
            }
        }
        let Some(run) = self.wb_ui.fc_session.as_ref() else {
            return changed;
        };
        let (started, bytes, session) = (
            run.started_at_ms,
            run.session.bytes_since(),
            run.session.clone(),
        );
        let age = now.saturating_sub(started);
        if age < freecode_pty::STARTUP_GRACE_MS
            || (bytes == 0 && age < freecode_pty::MIN_READY_AGE_MS)
        {
            return changed;
        }
        if now.saturating_sub(self.wb_ui.fc_last_sent) < freecode_pty::PACING_MS {
            return changed;
        }
        let Some(job) = freecode_pty::next_job(&jobs).cloned() else {
            return changed;
        };
        // Claim the job first: if this write fails, do not type anything.
        match freecode_pty::begin_send(&job.id, now) {
            Ok(true) => {}
            Ok(false) => return changed,
            Err(e) => {
                let msg = format!("freecode queue busy: {}", one_line(&e, 100));
                if self.wb_ui.fc_error != msg {
                    self.wb_ui.fc_error = msg;
                    changed = true;
                }
                return changed;
            }
        }
        let mode = job.mode_kind();
        session.send_text(&job.text);
        if mode.presses_enter() {
            session.write_bytes(b"\r");
        }
        if session.alive() {
            self.wb_ui.fc_last_sent = now;
            let (word, note) = freecode_pty::done_word(mode);
            match freecode_pty::finish(&job.id, word, note, now) {
                Ok(true) => {
                    self.toast(
                        format!("freecode job {} {word} ({}).", job.id, mode.as_str()),
                        if mode.presses_enter() {
                            pal().lime
                        } else {
                            pal().cyan
                        },
                    );
                }
                Ok(false) => {}
                Err(e) => {
                    // The text was typed; the job stays `sending` and is not
                    // retried, so it can never be delivered twice.
                    self.toast(
                        format!(
                            "freecode job {} was typed, but saving its status failed: {}",
                            job.id,
                            one_line(&e, 100)
                        ),
                        pal().amber,
                    );
                }
            }
            self.wb_ui.fc_error.clear();
        } else {
            let e = "freecode CLI closed before the job could be sent";
            let _ = freecode_pty::finish(&job.id, "error", e, now);
            self.wb_ui.fc_error = e.to_string();
            self.toast(format!("freecode job {}: {e}", job.id), pal().rose);
        }
        self.wb_ui.fc_pending = freecode_pty::pending_count();
        changed = true;
        let _ = cx;
        changed
    }

    /// `fc-open`: open (or focus) the real freecode CLI in a PTY.
    pub(super) fn wb_fc_open(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let p = pal();
        let Some(bin) = crate::freecode::cli_path() else {
            let note = "freecode CLI not found on PATH (the Desktop app alone cannot take sends; install freecode-sh)";
            self.wb_ui.fc_error = note.into();
            self.toast(note, p.amber);
            cx.notify();
            return;
        };
        if self
            .wb_ui
            .fc_session
            .as_ref()
            .is_some_and(|r| r.session.alive())
        {
            self.wb_ui.fc_error.clear();
            cx.notify();
            return;
        }
        let cwd = self.wb_provider_cwd();
        match PtySession::spawn_program(&bin, &[], &[], &cwd, WB_ROWS, WB_COLS) {
            Ok(session) => {
                crate::log::log_line(
                    crate::log::Level::Info,
                    "freecode",
                    &format!("opened freecode CLI PTY in {}", one_line(&cwd, 120)),
                );
                self.wb_ui.fc_session = Some(FcRun {
                    session,
                    snapshot: Arc::new(ScreenSnapshot::default()),
                    last_bytes: u64::MAX,
                    started_at_ms: now_ms(),
                    cwd: cwd.clone(),
                    was_alive: true,
                });
                self.wb_ui.fc_error.clear();
                self.toast(
                    format!("freecode CLI opened in {}.", one_line(&cwd, 44)),
                    p.lime,
                );
            }
            Err(e) => {
                let msg = format!("freecode CLI did not start: {}", one_line(&e, 140));
                self.wb_ui.fc_error = e;
                self.toast(msg, p.rose);
            }
        }
        cx.notify();
    }

    /// `fc-stop`: close the freecode CLI PTY.
    pub(super) fn wb_fc_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = self.wb_ui.fc_session.take() {
            run.session.terminate();
            self.toast("freecode CLI stopped.", pal().muted);
        }
        cx.notify();
    }

    /// `fc-enter`: the human presses Enter in the freecode CLI (used after a
    /// handoff job that loaded text without submitting it).
    pub(super) fn wb_fc_enter(&mut self, cx: &mut Context<Self>) {
        let alive = self
            .wb_ui
            .fc_session
            .as_ref()
            .is_some_and(|r| r.session.alive());
        if let Some(run) = self.wb_ui.fc_session.as_ref()
            && alive
        {
            run.session.write_bytes(b"\r");
            self.toast("Enter sent to the freecode CLI.", pal().cyan);
        } else {
            self.toast("freecode CLI is not running.", pal().amber);
        }
        cx.notify();
    }

    /// `fc-refresh`: refresh the pending count now.
    pub(super) fn wb_fc_refresh(&mut self, cx: &mut Context<Self>) {
        self.wb_ui.fc_pending = freecode_pty::pending_count();
        self.wb_ui.fc_checked_ms = 0;
        cx.notify();
    }

    /// freecode card: CLI state, account state, terms note, real PTY pane and
    /// the job queue. Rendered in the Freebuff center column in all widths.
    pub(super) fn wb_render_freecode_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pal();
        let cli_path = crate::freecode::cli_path();
        let cli = cli_path.is_some();
        let accounts = crate::freecode::read_freecode_accounts();
        let warning = crate::freecode::accounts_warning(&accounts);
        let cli_signed = accounts.cli.iter().any(|a| a.logged_in);
        let desktop_signed = accounts.desktop.iter().any(|a| a.logged_in);
        let pending = self.wb_ui.fc_pending;
        let alive = self
            .wb_ui
            .fc_session
            .as_ref()
            .is_some_and(|r| r.session.alive());
        let jobs = freecode_pty::jobs();
        let pending_color = if pending > 0 { p.amber } else { p.muted };

        let mut card = div()
            .id("freecode-card")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .flex_none()
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(hx(p.border))
            .bg(hx(p.panel))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .w_full()
                    .child(section_label("FREECODE · AUTOMATIC SENDS", p.muted))
                    .child(pill(
                        if cli { "CLI FOUND" } else { "CLI NOT FOUND" },
                        if cli { p.lime } else { p.muted },
                        0.10,
                        if cli { p.lime } else { p.muted },
                    ))
                    .child(pill(
                        format!("{pending} PENDING"),
                        pending_color,
                        0.10,
                        pending_color,
                    ))
                    .when(alive, |e| e.child(pill("PTY RUNNING", p.cyan, 0.10, p.cyan)))
                    .child(div().flex_1())
                    .child(
                        button_base("fc-refresh", "REFRESH", p.cyan, false).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.wb_fc_refresh(cx);
                            }),
                        ),
                    )
                    .child(
                        button_base("fc-open", "OPEN CLI", p.lime, false).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.wb_fc_open(window, cx);
                            }),
                        ),
                    )
                    .when(alive, |e| {
                        e.child(
                            button_base("fc-enter", "PRESS ENTER", p.amber, false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.wb_fc_enter(cx);
                                }),
                            ),
                        )
                        .child(
                            button_base("fc-stop", "STOP", p.rose, false).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.wb_fc_stop(cx);
                                }),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(hx(p.text_soft))
                    .whitespace_normal()
                    .child(
                        "Real interactive freecode CLI in a PTY (no wrapper, no API proxy). buffdeck-msg freecode send <text> types one prompt and presses Enter; add --handoff to load text only and press Enter yourself.",
                    ),
            )
            .child(
                div()
                    .text_size(px(10.))
                    .text_color(hx(p.amber))
                    .whitespace_normal()
                    .child(freecode_pty::TERMS_NOTE),
            );
        if !cli {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.faint))
                    .whitespace_normal()
                    .child(
                        "No freecode CLI on PATH. The Desktop app alone cannot take sends; automatic sends and handoff need the freecode CLI (freecode-sh).",
                    ),
            );
        }
        card = card.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .w_full()
                .font_family(FONT_MONO)
                .text_size(px(9.))
                .text_color(hx(p.muted))
                .child(if desktop_signed {
                    "desktop: signed in"
                } else {
                    "desktop: not signed in"
                })
                .child(if cli_signed {
                    "cli: signed in"
                } else {
                    "cli: not signed in"
                })
                .child("web: unknown"),
        );
        if let Some(w) = warning {
            card = card.child(msg_row(one_line(&w, 200), p.amber));
        }
        if !self.wb_ui.fc_error.trim().is_empty() {
            card = card.child(msg_row(one_line(&self.wb_ui.fc_error, 200), p.amber));
        }
        if alive && let Some(run) = self.wb_ui.fc_session.as_ref() {
            card = card.child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(9.))
                    .text_color(hx(p.muted))
                    .whitespace_normal()
                    .child(format!("freecode CLI in {}", one_line(&run.cwd, 100))),
            );
            let mut term = div()
                .id("fc-term")
                .flex()
                .flex_col()
                .gap_0()
                .w_full()
                .p_2()
                .rounded(px(8.))
                .bg(hx(p.term_bg))
                .border_1()
                .border_color(hxa(p.cyan, 0.4))
                .overflow_hidden();
            let snap_rows = &run.snapshot.rows;
            // Show the drawn rows from the top and stop after the last row
            // with text: a fresh TUI keeps its banner and prompt at the top.
            let last = snap_rows
                .iter()
                .rposition(|r| !r.is_empty())
                .map(|i| i + 1)
                .unwrap_or(0)
                .min(FC_TERM_ROWS);
            for runs in snap_rows.iter().take(last) {
                if runs.is_empty() {
                    term = term.child(div().h(px(14.)).flex_none().w_full());
                    continue;
                }
                let mut row = div()
                    .flex()
                    .flex_none()
                    .h(px(14.))
                    .w_full()
                    .items_center()
                    .overflow_hidden()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .line_height(px(14.));
                for r in runs {
                    if r.text.is_empty() {
                        continue;
                    }
                    let mut cell = div()
                        .flex_none()
                        .text_color(hx(r.fg))
                        .whitespace_nowrap()
                        .child(SharedString::from(r.text.as_str()));
                    if let Some(bg) = r.bg {
                        cell = cell.bg(hx(bg));
                    }
                    if r.bold {
                        cell = cell.font_weight(FontWeight::BOLD);
                    }
                    if r.cursor {
                        cell = cell.bg(hx(p.cyan)).text_color(hx(p.bg_deep));
                    }
                    row = row.child(cell);
                }
                term = term.child(row);
            }
            card = card.child(term);
        }
        if !jobs.is_empty() {
            let mut rows = div().flex().flex_col().gap_1().w_full();
            for j in jobs.iter().rev().take(FC_JOB_ROWS) {
                let color = job_color(&j.status);
                let mode = j.mode_kind();
                rows = rows.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .w_full()
                        .min_w_0()
                        .p_2()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(hxa(color, 0.3))
                        .bg(hx(p.bg_deep))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .flex_wrap()
                                .w_full()
                                .min_w_0()
                                .child(pill(
                                    one_line(&j.status, 10).to_uppercase(),
                                    color,
                                    0.10,
                                    color,
                                ))
                                .child(pill(mode.as_str().to_uppercase(), p.muted, 0.10, p.muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .font_family(FONT_MONO)
                                        .text_size(px(9.))
                                        .text_color(hx(p.muted))
                                        .child(one_line(&format!("{} · {}", j.id, j.note), 64)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(hx(p.text_soft))
                                .whitespace_normal()
                                .child(one_line(&j.text, 160)),
                        ),
                );
            }
            card = card.child(rows);
        }
        card.child(
            div()
                .text_size(px(10.))
                .text_color(hx(p.muted))
                .whitespace_normal()
                .child(
                    "Queue file: freecode_jobs.json (0600, works with BuffDeck closed). One job per tick, 1.5 s startup grace and 1.8 s pacing. Each job is claimed before typing, so it is never sent twice.",
                ),
        )
    }
}

/// Pair a job's mode word with its status for tests and logs.
#[allow(dead_code)]
pub(super) fn job_mode_word(mode: FcMode) -> &'static str {
    mode.as_str()
}

#[cfg(test)]
mod tests {
    // Import only the pure helpers: a glob import of the gpui prelude here
    // overflows the `#[test]` macro expansion.
    use super::{FcMode, job_color, job_mode_word};

    #[test]
    fn job_colors_are_distinct_for_live_states() {
        let pending = job_color("pending");
        let sent = job_color("sent");
        let err = job_color("error");
        assert_ne!(pending, sent);
        assert_ne!(pending, err);
        assert_eq!(job_color("sending"), pending);
        assert_eq!(job_color("loaded"), sent);
        assert_eq!(job_color("cancelled"), job_color("weird"));
    }

    #[test]
    fn mode_word_matches_queue_mode() {
        assert_eq!(job_mode_word(FcMode::Send), "send");
        assert_eq!(job_mode_word(FcMode::Handoff), "handoff");
    }
}
