use super::super::*;
use crate::attachments;

impl Control {
    /// Text for `buffdeck-msg list`: targets plus pending and dropped messages.
    pub(in crate::control) fn targets_with_messages(&self) -> String {
        let Ok(g) = self.inner.lock() else {
            return String::new();
        };
        let now = now_ms();
        let mut out = targets_text(&g.routes);
        out.push('\n');
        out.push_str(&messages_text(
            &g.pending_rows(now),
            &g.dropped_rows(now),
            &g.answered_rows(now),
        ));
        out.push_str(&Self::action_rows(&g, now));
        out
    }

    /// Text lines for the remote action log entries (`buffdeck-msg list`).
    fn action_rows(g: &Inner, now: i64) -> String {
        let rows: Vec<&LogEntry> = g
            .log
            .iter()
            .filter(|e| e.state == LogState::Action)
            .collect();
        if rows.is_empty() {
            return String::new();
        }
        let mut out = format!("Remote actions ({}):\n", rows.len());
        for e in rows.iter().rev().take(10) {
            out.push_str(&format!(
                "  {} ago  {} -> {}  {}  ({})\n",
                fmt_row_age((now - e.at).max(0)),
                e.from,
                e.target,
                e.preview,
                e.note
            ));
        }
        out
    }

    /// Grouped threads for the MESSAGES screen. The built list is cached by
    /// message revision and shared as an `Arc`, so a redraw neither rebuilds
    /// nor clones every thread timeline.
    pub fn threads_arc(&self) -> Arc<Vec<ThreadRow>> {
        let rev = self.revision();
        if let Ok(cache) = self.threads_cache.lock()
            && let Some((cached_rev, rows)) = cache.as_ref()
            && *cached_rev == rev
        {
            return rows.clone();
        }
        let rows = Arc::new(self.threads());
        if let Ok(mut cache) = self.threads_cache.lock() {
            *cache = Some((rev, rows.clone()));
        }
        rows
    }

    /// All message threads with ordered timelines, newest activity first.
    pub fn threads(&self) -> Vec<ThreadRow> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        let tid_of = |tid: &str, id: &str| {
            if tid.trim().is_empty() {
                id.to_string()
            } else {
                tid.to_string()
            }
        };
        let mut data: std::collections::BTreeMap<String, ThreadData> =
            std::collections::BTreeMap::new();
        for p in g.pending.values() {
            let tid = tid_of(&p.thread_id, &p.id);
            let text = if p.text.trim().is_empty() {
                p.preview.clone()
            } else {
                p.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: p.delivered_ms,
                    kind: threads::EntryKind::Prompt,
                    from: p.from.clone(),
                    to: p.target.clone(),
                    text,
                },
                &p.broadcast_id,
                &p.target,
            );
            for f in &p.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&p.id, f),
                    },
                );
            }
            if let Some(d) = &p.delivery
                && d.attempts > 0
            {
                thread_push(
                    &mut data,
                    &tid,
                    threads::TimelineEntry {
                        at_ms: p.delivered_ms + 1,
                        kind: threads::EntryKind::Attempt,
                        from: "queue".into(),
                        to: p.target.clone(),
                        text: format!("try {} failed: {}", d.attempts, d.last_error),
                    },
                    &p.broadcast_id,
                    &p.target,
                );
            }
        }
        for e in &g.log {
            // Remote action entries belong to the action log, not a thread.
            if e.state == LogState::Action {
                continue;
            }
            let tid = tid_of(&e.thread_id, &e.id);
            let created = if e.created_ms > 0 { e.created_ms } else { e.at };
            let prompt_text = if e.text.trim().is_empty() {
                e.preview.clone()
            } else {
                e.text.clone()
            };
            thread_push(
                &mut data,
                &tid,
                threads::TimelineEntry {
                    at_ms: created,
                    kind: threads::EntryKind::Prompt,
                    from: e.from.clone(),
                    to: e.target.clone(),
                    text: prompt_text,
                },
                &e.broadcast_id,
                &e.target,
            );
            for f in &e.files {
                thread_push_file(
                    &mut data,
                    &tid,
                    ThreadFile {
                        name: f.name.clone(),
                        size: f.size,
                        path: inbox_display_path(&e.id, f),
                    },
                );
            }
            let at = e.at.max(created);
            match e.state {
                LogState::Answered => {
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Answer,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Dropped => {
                    let kind = if e.note.trim() == "cancelled by sender" {
                        threads::EntryKind::Cancelled
                    } else {
                        threads::EntryKind::Dropped
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Retried => {
                    let retried_text = if e.retried_as.trim().is_empty() {
                        e.note.clone()
                    } else {
                        format!("retried as #{}", e.retried_as)
                    };
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at,
                            kind: threads::EntryKind::Dropped,
                            from: e.target.clone(),
                            to: e.from.clone(),
                            text: e.note.clone(),
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                    thread_push(
                        &mut data,
                        &tid,
                        threads::TimelineEntry {
                            at_ms: at + 1,
                            kind: threads::EntryKind::Retried,
                            from: e.from.clone(),
                            to: e.target.clone(),
                            text: retried_text,
                        },
                        &e.broadcast_id,
                        &e.target,
                    );
                }
                LogState::Action | LogState::Unknown => {}
            }
        }
        let mut out: Vec<ThreadRow> = data
            .into_iter()
            .map(|(id, d)| {
                let mut entries = d.entries;
                entries.sort_by_key(|e| e.at_ms);
                // The first prompt starts the thread; later prompts are follow-ups.
                let mut seen_prompt = false;
                for e in entries.iter_mut() {
                    if e.kind == threads::EntryKind::Prompt {
                        if seen_prompt {
                            e.kind = threads::EntryKind::FollowUp;
                        } else {
                            seen_prompt = true;
                        }
                    }
                }
                let state = threads::update_thread_state(&entries);
                let participants = threads::participants(&entries);
                let last_ms = entries.iter().map(|e| e.at_ms).max().unwrap_or(0);
                let message_count = entries
                    .iter()
                    .filter(|e| {
                        matches!(
                            e.kind,
                            threads::EntryKind::Prompt | threads::EntryKind::FollowUp
                        )
                    })
                    .count();
                ThreadRow {
                    id,
                    participants,
                    state,
                    broadcast_id: d.broadcast_id,
                    target: d.target,
                    entries,
                    last_ms,
                    message_count,
                    files: d.files,
                }
            })
            .collect();
        out.sort_by_key(|t| std::cmp::Reverse(t.last_ms));
        out
    }

    /// Plain-text timeline of one thread for `buffdeck-msg list --thread <tid>`.
    pub fn thread_text(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        let people = if t.participants.is_empty() {
            "-".to_string()
        } else {
            t.participants.join(", ")
        };
        let mut out = format!("#{}  {}  [{}]\n", t.id, people, t.state.label());
        if !t.broadcast_id.is_empty() {
            out.push_str(&format!("broadcast: {}\n", t.broadcast_id));
        }
        for e in &t.entries {
            use chrono::TimeZone as _;
            let stamp = chrono::Local
                .timestamp_millis_opt(e.at_ms)
                .single()
                .map(|d| d.format("%H:%M:%S").to_string())
                .unwrap_or_else(|| "--:--:--".into());
            out.push_str(&format!(
                "  {}  {:<9} {} -> {}: {}\n",
                stamp,
                e.kind.label(),
                e.from,
                e.to,
                e.text.replace('\n', " ")
            ));
        }
        for f in &t.files {
            out.push_str(&format!(
                "  file      {} ({}) {}\n",
                f.name,
                attachments::human_size(f.size),
                f.path
            ));
        }
        Some(out)
    }

    /// Markdown export of one thread (MESSAGES â†’ EXPORT THREAD).
    pub fn thread_markdown(&self, tid: &str) -> Option<String> {
        let t = self.threads().into_iter().find(|t| t.id == tid.trim())?;
        Some(threads::thread_markdown(&threads::Thread {
            id: t.id,
            participants: t.participants,
            entries: t.entries,
        }))
    }
}
