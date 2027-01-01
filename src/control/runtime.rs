use super::*;

impl Control {
    /// Start the loopback control server, the reply forwarder and the helper command.
    pub fn start() -> Arc<Control> {
        install_helper();
        let token = random_token();
        let listener = TcpListener::bind("127.0.0.1:0").ok();
        let port = listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(0);
        if port > 0 {
            let dir = config::buffdeck_home();
            let _ = fs::create_dir_all(&dir);
            let path = ctl_env_path();
            let text = format!("BUFFDECK_CTL_PORT={}\nBUFFDECK_CTL_TOKEN={}\n", port, token);
            if fs::write(&path, text).is_ok() {
                crate::platform::set_private(&path);
            }
        }
        let (out_tx, out_rx) = mpsc::channel::<Outbound>();
        let mut inner = Inner {
            remote_approve: true,
            ..Inner::default()
        };
        load_messages(&mut inner);
        let ctl = Arc::new(Control {
            token,
            inner: Mutex::new(inner),
            out_tx: Mutex::new(out_tx),
            outbound_retry: Mutex::new(Vec::new()),
            retry_signal: Arc::new(RetrySignal::new()),
            pairing: Mutex::new(None),
            nonces: Mutex::new(peers::NonceCache::new()),
            build_inflight: AtomicBool::new(false),
            build_last_ms: AtomicI64::new(0),
            build_idle: AtomicBool::new(false),
            build_step_lock: Mutex::new(()),
            a2a_inflight: AtomicBool::new(false),
            a2a_last_ms: AtomicI64::new(0),
            plan_block: AtomicBool::new(false),
            task_board_sync_ms: AtomicI64::new(0),
            claims_replayed: AtomicBool::new(false),
            threads_cache: Mutex::new(None),
            live: LiveDoor::new(),
            tick_wake: Mutex::new(None),
            tick_pending: AtomicBool::new(false),
        });
        {
            let ctl = ctl.clone();
            thread::spawn(move || {
                while let Ok(job) = out_rx.recv() {
                    let sender = ctl.local_pc_name();
                    if let Err(e) = signed_post_json(&job.url, &job.body, 3000, &job.peer, &sender)
                    {
                        bd_log!(
                            error,
                            "control",
                            "could not send to {}: {} (will retry)",
                            job.url,
                            e
                        );
                        let now = now_ms();
                        let mut delivery = Delivery::queued(now, mailbox::DEFAULT_HOLD_MS);
                        delivery.record_failure(now, &e);
                        if let Ok(mut q) = ctl.outbound_retry.lock() {
                            q.push(OutJob { job, delivery });
                        }
                        ctl.retry_signal.notify();
                    }
                }
            });
        }
        {
            // Sender-side retry queue. The worker blocks on retry_signal while
            // no delivery waits (no idle polling); a weak reference lets it exit
            // when the Control is dropped (tests create several per process).
            let weak = Arc::downgrade(&ctl);
            let retry_signal = ctl.retry_signal.clone();
            thread::spawn(move || {
                loop {
                    retry_signal.clear();
                    let pending = match weak.upgrade() {
                        Some(ctl) => ctl.retry_work_pending(),
                        None => break,
                    };
                    if !pending {
                        retry_signal.wait(None);
                        continue;
                    }
                    retry_signal.wait(Some(150));
                    match weak.upgrade() {
                        Some(ctl) => ctl.retry_tick(),
                        None => break,
                    }
                }
            });
        }
        if let Some(listener) = listener {
            // Blocking accept: no idle polling; each request wakes the tick.
            let _ = listener.set_nonblocking(false);
            let c = ctl.clone();
            thread::spawn(move || {
                loop {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let c2 = c.clone();
                            thread::spawn(move || {
                                handle_ctl_conn(c2.clone(), stream);
                                c2.wake_tick();
                            });
                        }
                        Err(_) => thread::sleep(Duration::from_millis(100)),
                    }
                }
            });
        }
        ctl
    }

    /// Store the tick loop wake handle for control requests.
    pub fn set_tick_waker(&self, wake: crate::app::wake::AppWake) {
        if let Ok(mut g) = self.tick_wake.lock() {
            *g = Some(wake);
        }
    }

    /// Wake the app tick after an HTTP control request or fleet message.
    pub fn wake_tick(&self) {
        self.tick_pending.store(true, Ordering::SeqCst);
        let wake = self.tick_wake.lock().ok().and_then(|g| g.clone());
        if let Some(w) = wake {
            w.notify_full();
        }
    }

    /// Take the pending control wake flag.
    pub fn take_tick_pending(&self) -> bool {
        self.tick_pending.swap(false, Ordering::SeqCst)
    }

    pub fn set_routes(&self, routes: Routes) {
        if let Ok(mut g) = self.inner.lock() {
            g.routes = routes;
            let now = now_ms();
            self.prune_locked(&mut g, now);
        }
    }

    /// Queued local terminal injections, for the app tick to type into the PTY.
    pub fn take_injections(&self) -> Vec<Injection> {
        self.inner
            .lock()
            .map(|mut g| g.inject.drain(..).collect())
            .unwrap_or_default()
    }

    /// Put an injection back at the front of the queue (target not ready yet).
    pub fn requeue_injection(&self, inj: Injection) {
        if let Ok(mut g) = self.inner.lock() {
            g.inject.push_front(inj);
        }
    }

    /// Slots the app should start so they can receive a message.
    pub fn take_starts(&self) -> Vec<usize> {
        self.inner
            .lock()
            .map(|mut g| std::mem::take(&mut g.starts))
            .unwrap_or_default()
    }

    /// `POST /ctl/open-folder`: queue an existing folder for the app tick to
    /// open in the next free account tab.
    pub fn request_open_folder(&self, folder: &str) -> Value {
        let Some(path) = open_folder_path(folder) else {
            return err_json("folder not found");
        };
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.open_folders.len() >= 32 {
            return err_json("too many folders queued");
        }
        g.open_folders.push_back(path.clone());
        json!({"ok": true, "queued": true, "folder": path})
    }

    /// Folders queued by `buffdeck-msg open-folder`, for the app tick.
    pub fn take_open_folders(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|mut g| g.open_folders.drain(..).collect())
            .unwrap_or_default()
    }

    /// Queue one validated brain command for the app tick.
    pub fn request_brain_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.brain_commands.len() >= 32 {
            return err_json("too many brain commands queued");
        }
        g.brain_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Brain commands queued by `buffdeck-msg brain ...`, for the app tick.
    pub fn take_brain_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.brain_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's brain state for `buffdeck-msg brain status`.
    pub fn set_brain_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.brain_status = status;
        }
    }

    /// Last brain state snapshot (null before the app's first tick).
    pub fn brain_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.brain_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Queue one validated autonomy command for the app tick.
    pub fn request_autonomy_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.autonomy_commands.len() >= 32 {
            return err_json("too many autonomy commands queued");
        }
        g.autonomy_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Autonomy commands queued by `buffdeck-msg autonomy ...`, for the app tick.
    pub fn take_autonomy_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.autonomy_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's autonomy state for `buffdeck-msg autonomy status`.
    pub fn set_autonomy_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.autonomy_status = status;
        }
    }

    /// Last autonomy state snapshot (null before the app's first tick).
    pub fn autonomy_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.autonomy_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Queue one validated prompt-queue command for the app tick.
    pub fn request_queue_command(&self, cmd: Value) -> Value {
        let Ok(mut g) = self.inner.lock() else {
            return err_json("state error");
        };
        if g.queue_commands.len() >= 64 {
            return err_json("too many queue commands queued");
        }
        g.queue_commands.push_back(cmd);
        json!({"ok": true, "queued": true})
    }

    /// Prompt queue commands queued by `buffdeck-msg queue ...`.
    pub fn take_queue_commands(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|mut g| g.queue_commands.drain(..).collect())
            .unwrap_or_default()
    }

    /// Publish the app's prompt queue state for `buffdeck-msg queue list`.
    pub fn set_queue_status(&self, status: Value) {
        if let Ok(mut g) = self.inner.lock() {
            g.queue_status = status;
        }
    }

    /// Last prompt queue snapshot (null before the app's first publish).
    pub fn queue_status(&self) -> Value {
        self.inner
            .lock()
            .map(|g| g.queue_status.clone())
            .unwrap_or(Value::Null)
    }

    /// Set the PLAN-mode BuffDeck build gate. The app syncs this with the
    /// visible chat composer's PLAN / BUILD mode (see `views_chat.rs` and
    /// `views_deck.rs`).
    pub fn set_plan_block(&self, on: bool) {
        self.plan_block.store(on, Ordering::Relaxed);
    }

    /// True while the visible chat is in PLAN mode. Build writes and verify
    /// runs are refused until the gate is cleared by BUILD mode.
    pub fn plan_blocked(&self) -> bool {
        self.plan_block.load(Ordering::Relaxed)
    }

    /// Refuse BuffDeck build writes and verify runs while PLAN is on.
    pub(crate) fn plan_gate(&self) -> Result<(), String> {
        if self.plan_blocked() {
            Err(crate::plan::PLAN_BLOCK_MESSAGE.to_string())
        } else {
            Ok(())
        }
    }

    /// Changes whenever the pending/dropped message lists change.
    pub fn revision(&self) -> u64 {
        self.inner.lock().map(|g| g.rev).unwrap_or(0)
    }

    /// Messages waiting for a reply and recent dropped messages: `(pending, dropped)`.
    pub fn message_rows(&self) -> (Vec<MsgRow>, Vec<MsgRow>) {
        let Ok(g) = self.inner.lock() else {
            return (Vec::new(), Vec::new());
        };
        let now = now_ms();
        (g.pending_rows(now), g.dropped_rows(now))
    }

    /// Answered messages from the saved log, newest first.
    pub fn log_rows(&self) -> Vec<MsgRow> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        g.answered_rows(now_ms())
    }
}
