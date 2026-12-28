use super::*;

#[derive(Default)]
pub(crate) struct Inner {
    pub(crate) routes: Routes,
    pub(crate) pending: HashMap<String, Pending>,
    /// Recent dropped messages, oldest first.
    pub(crate) dropped: VecDeque<Dropped>,
    /// Saved log of resolved messages (answered and dropped), oldest first.
    pub(crate) log: VecDeque<LogEntry>,
    pub(crate) waiters: HashMap<String, mpsc::Sender<Result<ReplyMsg, String>>>,
    pub(crate) inject: VecDeque<Injection>,
    pub(crate) starts: Vec<usize>,
    /// Folders requested through `/ctl/open-folder`, for the app tick to open.
    pub(crate) open_folders: VecDeque<String>,
    pub(crate) seq: u64,
    /// Bumped on every pending/dropped/log change so the UI redraws.
    pub(crate) rev: u64,
    /// Per-slot sender context for `--with-context` handoff blocks.
    pub(crate) sender_ctx: Vec<SenderContext>,
    /// Fallback sender context (the active tab) for helper calls without BUFFDECK_SLOT.
    pub(crate) last_sender_ctx: SenderContext,
    /// Remote action requests waiting for APPROVE or DENY (item 27).
    pub(crate) remote_requests: VecDeque<RemoteRequest>,
    /// True when a remote action needs APPROVE on this PC before it runs.
    pub(crate) remote_approve: bool,
    /// Last remote action time per peer name (5 s rate limit).
    pub(crate) remote_rate: HashMap<String, i64>,
    /// Local actions the app must run for approved remote requests.
    pub(crate) app_commands: VecDeque<AppCommand>,
    /// Brain commands requested through `/ctl/brain`, for the app tick.
    pub(crate) brain_commands: VecDeque<Value>,
    /// Last brain snapshot written by the app (`buffdeck-msg brain status`).
    pub(crate) brain_status: Value,
    /// Autonomy commands requested through `/ctl/autonomy`, for the app tick.
    pub(crate) autonomy_commands: VecDeque<Value>,
    /// Last autonomy snapshot written by the app (`buffdeck-msg autonomy status`).
    pub(crate) autonomy_status: Value,
    /// Prompt queue commands requested through `/ctl/queue`, for the app tick.
    pub(crate) queue_commands: VecDeque<Value>,
    /// Last prompt queue snapshot written by the app (`buffdeck-msg queue list`).
    pub(crate) queue_status: Value,
    /// Last time expired inbox folders were cleaned (ms).
    pub(crate) last_inbox_clean: i64,
    /// Per-slot worker quota pause end time (ms); 0 means not paused.
    pub(crate) quota_paused_until: [i64; MAX_PROFILES],
    /// Active claims pulled from paired PCs (bus topic `claims`).
    pub(crate) remote_claims: Vec<crate::claims::Claim>,
    /// Recent `/msg` arrival times per peer (10 per minute limit).
    pub(crate) msg_rate: HashMap<String, Vec<i64>>,
    /// Recent `/task-assign` arrivals per peer (10 per minute limit).
    pub(crate) task_rate: HashMap<String, Vec<i64>>,
    /// Recent `/worker-send` arrivals per peer (20 per minute limit).
    pub(crate) worker_rate: HashMap<String, Vec<i64>>,
    /// Recent `/worker-list` and `/worker-cancel` arrivals per peer (30/min).
    pub(crate) worker_admin_rate: HashMap<String, Vec<i64>>,
    pub(crate) pulse_rate: HashMap<String, Vec<i64>>,
    /// Local task ids and updated_at values already published to peers.
    pub(crate) task_published: BTreeMap<String, i64>,
    pub(crate) task_published_loaded: bool,
    /// Factory leases accepted from signed peer calls, keyed by canonical root.
    pub(crate) factory_leases: HashMap<String, crate::control::remote::factories::FactoryLease>,
    /// Factory commands queued by signed peer calls for the app tick.
    pub(crate) factory_commands: VecDeque<crate::control::remote::factories::FactoryCommand>,
}

pub(crate) fn messages_path() -> std::path::PathBuf {
    config::buffdeck_home().join("messages.json")
}

/// Write the message log and pending messages to `messages.json` (atomic rename).
pub(crate) fn persist_locked(g: &Inner) {
    let saved = SavedMessages {
        log: g.log.iter().cloned().collect(),
        pending: g
            .pending
            .values()
            .map(|p| SavedPending {
                id: p.id.clone(),
                from: p.from.clone(),
                target: p.target.clone(),
                preview: p.preview.clone(),
                delivered_ms: p.delivered_ms,
                text: p.text.clone(),
                target_raw: p.target_raw.clone(),
                from_slot: p.from_slot,
                local_origin: p.local_origin,
                delivery: p.delivery.clone(),
                slot: p.slot,
                local_delivery: p.local_delivery,
                auto: p.auto,
                thread_id: p.thread_id.clone(),
                broadcast_id: p.broadcast_id.clone(),
                files: p.files.clone(),
            })
            .collect(),
    };
    let path = messages_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match serde_json::to_string_pretty(&saved) {
        Ok(text) => {
            let tmp = path.with_extension("json.tmp");
            if let Err(e) = write_private(&tmp, text.as_bytes()) {
                bd_log!(error, "control", "could not write messages.json: {}", e);
            } else if let Err(e) = fs::rename(&tmp, &path) {
                bd_log!(error, "control", "could not replace messages.json: {}", e);
            }
        }
        Err(e) => bd_log!(error, "control", "could not encode messages.json: {}", e),
    }
}

/// Load the saved message log. Pending messages from the last run cannot be answered
/// (their tabs are gone), so they move to the dropped list with a clear reason.
pub(crate) fn load_messages(g: &mut Inner) {
    let text = match fs::read_to_string(messages_path()) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
        Err(e) => {
            bd_log!(error, "control", "could not read messages.json: {}", e);
            return;
        }
    };
    let saved = match serde_json::from_str::<SavedMessages>(&text) {
        Ok(s) => s,
        Err(e) => {
            bd_log!(error, "control", "could not parse messages.json: {}", e);
            return;
        }
    };
    bd_log!(
        info,
        "control",
        "loaded message log: {} rows, {} pending",
        saved.log.len(),
        saved.pending.len()
    );
    for e in saved.log {
        g.log.push_back(e);
    }
    while g.log.len() > MAX_LOG {
        g.log.pop_front();
    }
    // Rebuild the dropped list from the saved log, so old failures stay visible on
    // the Fleet card and can be retried after a restart.
    g.dropped.clear();
    for e in g.log.iter().filter(|e| e.state == LogState::Dropped) {
        g.dropped.push_back(Dropped::from_log(e));
    }
    while g.dropped.len() > MAX_DROPPED {
        g.dropped.pop_front();
    }
    let now = now_ms();
    let mut lost = saved.pending;
    lost.sort_by_key(|p| p.delivered_ms);
    for p in lost {
        // A queued outgoing message with hold time left resumes after a clean
        // restart; one past its hold deadline expires with the deadline reason.
        if let Some(d) = &p.delivery
            && matches!(d.state, DeliveryState::Queued | DeliveryState::Sent)
        {
            if d.hold_until > now {
                let id = p.id.clone();
                g.pending.insert(id, p.into_pending());
                continue;
            }
            let reason = Delivery::expire_reason(d.hold_ms);
            let mut d2 = d.clone();
            d2.expire(now);
            let mut drop = Dropped::from_saved_pending(&p, &reason, now);
            drop.delivery = Some(d2);
            g.log.push_back(LogEntry::from_dropped(&drop));
            g.dropped.push_back(drop);
            continue;
        }
        let reason = "BuffDeck restarted before a reply arrived";
        let d = Dropped::from_saved_pending(&p, reason, now);
        g.log.push_back(LogEntry::from_dropped(&d));
        g.dropped.push_back(d);
    }
    while g.log.len() > MAX_LOG {
        g.log.pop_front();
    }
    while g.dropped.len() > MAX_DROPPED {
        g.dropped.pop_front();
    }
    persist_locked(g);
}

/// Loop guard: refuse new messages when one target already has too many waiting.
pub(crate) fn too_many_pending(g: &Inner, target_s: &str) -> Option<String> {
    let n = g.pending.values().filter(|p| p.target == target_s).count();
    if n >= MAX_PENDING_PER_TARGET {
        Some(format!(
            "too many pending messages to {} ({} waiting). Wait for replies or cancel some with: buffdeck-msg cancel <id>",
            target_s, n
        ))
    } else {
        None
    }
}

impl Inner {
    pub(crate) fn touch(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    pub(crate) fn push_dropped(&mut self, d: Dropped) {
        self.log.push_back(LogEntry::from_dropped(&d));
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
        self.dropped.push_back(d);
        while self.dropped.len() > MAX_DROPPED {
            self.dropped.pop_front();
        }
        self.touch();
        persist_locked(self);
    }

    /// File an answered message in the saved log.
    pub(crate) fn push_answered(&mut self, p: &Pending, text: &str, auto: bool, at: i64) {
        self.log.push_back(LogEntry {
            id: p.id.clone(),
            from: p.from.clone(),
            target: p.target.clone(),
            preview: p.preview.clone(),
            state: LogState::Answered,
            note: truncate_chars(&collapse_text(text), 300),
            at,
            auto,
            text: p.text.clone(),
            target_raw: p.target_raw.clone(),
            from_slot: p.from_slot,
            local_origin: p.local_origin,
            delivery: p.delivery.clone(),
            thread_id: p.thread_id.clone(),
            broadcast_id: p.broadcast_id.clone(),
            created_ms: p.delivered_ms,
            retried_as: String::new(),
            files: p.files.clone(),
        });
        while self.log.len() > MAX_LOG {
            self.log.pop_front();
        }
        self.touch();
        persist_locked(self);
    }

    /// Remove pending messages older than 30 minutes and return them, oldest first.
    /// Queued outgoing messages use their own hold deadline instead.
    pub(crate) fn prune(&mut self, now: i64) -> Vec<Pending> {
        let mut old: Vec<Pending> = self
            .pending
            .values()
            .filter(|p| p.delivery.is_none() && now - p.delivered_ms > 30 * 60_000)
            .cloned()
            .collect();
        old.sort_by_key(|p| p.delivered_ms);
        for p in &old {
            self.pending.remove(&p.id);
        }
        old
    }

    /// Messages that wait for a reply, longest waiting first.
    pub(crate) fn pending_rows(&self, now: i64) -> Vec<MsgRow> {
        let mut rows: Vec<MsgRow> = self
            .pending
            .values()
            .map(|p| {
                let (note, queued) = if let Some(d) = &p.delivery {
                    (d.next_try_text(now), d.state == DeliveryState::Queued)
                } else if p.auto {
                    ("auto-reply when the turn ends".to_string(), false)
                } else if p.local_delivery {
                    ("queued · auto-reply when the turn ends".to_string(), false)
                } else {
                    ("waiting for the other PC".to_string(), false)
                };
                MsgRow {
                    id: p.id.clone(),
                    from: p.from.clone(),
                    target: p.target.clone(),
                    preview: p.preview.clone(),
                    note,
                    age_ms: (now - p.delivered_ms).max(0),
                    state: MsgState::Waiting,
                    auto: p.auto,
                    retryable: false,
                    queued,
                    thread_id: if p.thread_id.is_empty() {
                        p.id.clone()
                    } else {
                        p.thread_id.clone()
                    },
                    broadcast_id: p.broadcast_id.clone(),
                    files: p.files.len(),
                }
            })
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.age_ms));
        rows
    }

    /// Dropped messages, newest first.
    pub(crate) fn dropped_rows(&self, now: i64) -> Vec<MsgRow> {
        self.dropped
            .iter()
            .rev()
            .map(|d| MsgRow {
                id: d.id.clone(),
                from: d.from.clone(),
                target: d.target.clone(),
                preview: d.preview.clone(),
                note: d.reason.clone(),
                age_ms: (now - d.at).max(0),
                state: MsgState::Dropped,
                auto: false,
                retryable: d.local_origin
                    && !d.text.trim().is_empty()
                    && !d.target_raw.trim().is_empty(),
                queued: false,
                thread_id: if d.thread_id.is_empty() {
                    d.id.clone()
                } else {
                    d.thread_id.clone()
                },
                broadcast_id: d.broadcast_id.clone(),
                files: 0,
            })
            .collect()
    }

    /// Answered messages from the saved log, newest first.
    pub(crate) fn answered_rows(&self, now: i64) -> Vec<MsgRow> {
        self.log
            .iter()
            .rev()
            .filter(|e| e.state == LogState::Answered)
            .map(|e| MsgRow {
                id: e.id.clone(),
                from: e.from.clone(),
                target: e.target.clone(),
                preview: e.preview.clone(),
                note: e.note.clone(),
                age_ms: (now - e.at).max(0),
                state: MsgState::Answered,
                auto: e.auto,
                retryable: false,
                queued: false,
                thread_id: if e.thread_id.is_empty() {
                    e.id.clone()
                } else {
                    e.thread_id.clone()
                },
                broadcast_id: e.broadcast_id.clone(),
                files: e.files.len(),
            })
            .collect()
    }
}

// ------------------------------------------------------------------ setup

pub(crate) fn random_token() -> String {
    let mut bytes = [0u8; 16];
    let mut ok = false;
    if let Ok(mut f) = fs::File::open("/dev/urandom")
        && f.read_exact(&mut bytes).is_ok()
    {
        ok = true;
    }
    if !ok {
        let seed = format!(
            "{:x}-{:x}-{:?}",
            now_ms(),
            std::process::id(),
            std::thread::current().id()
        );
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = seed.as_bytes().get(i).copied().unwrap_or(i as u8) ^ (i as u8).wrapping_mul(31);
        }
    }
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}
