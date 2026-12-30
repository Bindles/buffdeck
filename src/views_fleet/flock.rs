//! FLOCK SYSTEM card: read-only view of the shared flock folder.

use super::*;
use crate::flock_state::{BusyState, FlockState, read_flock};
use crate::workers::flock_dir;

fn text_line(text: impl Into<SharedString>, color: u32, size: f32) -> Div {
    div()
        .font_family(FONT_MONO)
        .text_size(px(size))
        .text_color(hx(color))
        .whitespace_normal()
        .min_w_0()
        .child(text.into())
}

fn join_or_unknown(items: &[String]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(", ")
    }
}

impl AppView {
    /// FLOCK SYSTEM: machines, presence, load, accounts, jobs and leader from
    /// the shared flock folder. Display only; it never writes to the flock.
    pub(super) fn flock_system_card(&self) -> AnyElement {
        let p = pal();
        let root = flock_dir();
        let st: FlockState = read_flock(&root);
        let accent = if st.found { p.cyan } else { p.amber };

        let mut body = div().flex().flex_col().gap_2().w_full().min_w_0();

        if !st.found {
            body = body.child(text_line(
                format!("flock folder not found at {}", st.root),
                p.amber,
                10.5,
            ));
            return crate::views_common::card(
                "FLOCK SYSTEM · read-only",
                "no flock folder on this PC",
                accent,
                body.into_any_element(),
            )
            .into_any_element();
        }

        // Leader and paths actually read.
        let leader = if st.leader.is_empty() {
            "leader unknown".to_string()
        } else {
            format!("LEADER: {}", st.leader)
        };
        body = body.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .w_full()
                .child(pill(leader, p.violet, 0.12, p.violet))
                .child(pill("READ-ONLY", p.muted, 0.08, p.muted)),
        );
        let paths = &st.paths;
        body = body.child(text_line(
            format!(
                "paths: {} · {} · {} · {}/ · {}/queue.md · etc/flock.conf",
                paths.presence, paths.status_txt, paths.leader, paths.jobs, paths.jobs
            ),
            p.muted,
            9.5,
        ));

        // Per-machine rows.
        for m in &st.machines {
            let (color, label) = match m.busy {
                BusyState::Busy => (p.lime, "BUSY"),
                BusyState::Idle => (p.cyan, "IDLE"),
                BusyState::Unknown => (p.muted, "UNKNOWN"),
            };
            let status = if m.status_line.is_empty() {
                "no status line (not reporting)".to_string()
            } else {
                m.status_line.clone()
            };
            let mut detail = Vec::new();
            if m.has_probe {
                let mut probe = Vec::new();
                if !m.probe_box.is_empty() {
                    probe.push(format!("box={}", m.probe_box));
                }
                if !m.probe_freebuff.is_empty() {
                    probe.push(format!("freebuff={}", m.probe_freebuff));
                }
                if !m.probe_kind.is_empty() {
                    probe.push(format!("probe={}", m.probe_kind));
                }
                if !probe.is_empty() {
                    detail.push(probe.join(" "));
                }
                if !m.last_event.is_empty() {
                    detail.push(format!("last event {}", m.last_event));
                }
            } else {
                detail.push("no presence row".into());
            }
            if !m.load.is_empty() {
                detail.push(format!("load {}", m.load));
            }
            let mut agent = Vec::new();
            if !m.agent_status.is_empty() {
                agent.push(format!("{} {}", m.agent, m.agent_status));
            }
            if !m.card.is_empty() {
                agent.push(m.card.clone());
            }
            if !agent.is_empty() {
                detail.push(agent.join(" · "));
            }
            let accounts = if m.accounts.is_empty() {
                "none".to_string()
            } else {
                m.accounts.join(", ")
            };

            let heartbeat_line = match m.heartbeat_age_minutes {
                Some(age) => format!(
                    "heartbeat {}m{}",
                    age,
                    if m.heartbeat_stale { " (stale)" } else { "" }
                ),
                None => "heartbeat missing".to_string(),
            };
            detail.push(heartbeat_line);
            detail.push(format!("accounts {}", accounts));

            let mut row_box = div()
                .flex()
                .flex_col()
                .gap_1()
                .w_full()
                .min_w_0()
                .p(px(8.))
                .rounded(px(9.))
                .bg(hxa(p.bg_deep, 0.6))
                .border_1()
                .border_color(hx(p.border));
            row_box = row_box.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(12.))
                            .text_color(hx(p.text))
                            .child(format!("{} ({})", m.label, m.key)),
                    )
                    .child(pill(label, color, 0.12, color))
                    .when(m.heartbeat_stale, |el| {
                        el.child(pill("STALE", p.rose, 0.12, p.rose))
                    })
                    .when(m.seats.iter().any(|s| s.inbox_failed > 0), |el| {
                        el.child(pill("FAILED", p.rose, 0.12, p.rose))
                    })
                    .child(text_line(status, p.text, 10.5)),
            );
            row_box = row_box.child(text_line(detail.join(" · "), p.text_soft, 10.));
            for s in &m.seats {
                let mut parts: Vec<String> = Vec::new();
                if s.inbox_unread > 0 {
                    parts.push(format!("inbox unread {}", s.inbox_unread));
                    if s.syncing() {
                        parts.push("syncing".to_string());
                    }
                } else {
                    parts.push("inbox clear".to_string());
                }
                match s.last_answer_minutes {
                    Some(age) => parts.push(format!("last answer {}m", age)),
                    None => parts.push("no answer yet".to_string()),
                }
                if s.inbox_failed > 0 {
                    parts.push(format!(
                        "FAILED {} note{}",
                        s.inbox_failed,
                        if s.inbox_failed == 1 { "" } else { "s" }
                    ));
                }
                let mut seat_box = div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .min_w_0()
                    .pl(px(6.))
                    .border_l_2()
                    .border_color(hxa(p.border, 0.8));
                seat_box = seat_box.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.))
                                .text_color(hx(p.cyan))
                                .child(s.agent.clone()),
                        )
                        .when(s.inbox_failed > 0, |el| {
                            el.child(pill("FAILED", p.rose, 0.12, p.rose))
                        })
                        .child(text_line(parts.join(" · "), p.text_soft, 10.)),
                );
                if s.inbox_failed > 0 {
                    let why = if s.inbox_failed_error.is_empty() {
                        "(no answer file)".to_string()
                    } else {
                        s.inbox_failed_error.clone()
                    };
                    seat_box = seat_box.child(text_line(
                        format!("FAILED {}: {}", s.inbox_failed_note, why),
                        p.rose,
                        10.,
                    ));
                }
                row_box = row_box.child(seat_box);
            }
            body = body.child(row_box);
        }

        // Accounts file note when missing or empty.
        if !st.accounts_note.is_empty() {
            body = body.child(text_line(st.accounts_note.clone(), p.amber, 10.));
        }

        // Job state.
        let jobs = &st.jobs;
        let mut job_lines = Vec::new();
        if !jobs.summary.is_empty() {
            job_lines.push(format!("queue: {}", jobs.summary));
        }
        job_lines.push(format!("running: {}", join_or_unknown(&jobs.running)));
        job_lines.push(format!("queued: {}", join_or_unknown(&jobs.queued)));
        if jobs.blocked.is_empty() {
            job_lines.push("blocked: none".into());
        } else {
            for b in &jobs.blocked {
                job_lines.push(format!("blocked: {} — {}", b.id, b.reason));
            }
        }
        if let Some(w) = jobs.waiting {
            job_lines.push(format!("worker waiting: {}", if w { "yes" } else { "no" }));
        }
        let mut job_box = div()
            .flex()
            .flex_col()
            .gap_1()
            .w_full()
            .min_w_0()
            .p(px(8.))
            .rounded(px(9.))
            .bg(hxa(p.bg_deep, 0.6))
            .border_1()
            .border_color(hx(p.border))
            .child(section_label("JOBS", p.cyan));
        for line in job_lines {
            let color = if line.starts_with("blocked:") && line != "blocked: none" {
                p.amber
            } else {
                p.text_soft
            };
            job_box = job_box.child(text_line(line, color, 10.));
        }
        body = body.child(job_box);

        crate::views_common::card(
            "FLOCK SYSTEM · read-only",
            "machines, presence, load, accounts, jobs and leader from the flock share",
            accent,
            body.into_any_element(),
        )
        .into_any_element()
    }
}
