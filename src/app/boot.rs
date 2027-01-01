use super::*;

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let font_id = window.text_system().resolve_font(&font(FONT_MONO));
        let measured = f32::from(window.text_system().layout_width(
            font_id,
            px(crate::views_deck::TERM_FONT),
            '0',
        ));
        let cell_w = if measured.is_finite() && measured > 4.0 && measured < 20.0 {
            measured
        } else {
            8.1
        };
        let mut settings = config::load_settings();
        // Old shared message keys move into peers.json once; settings keeps no key.
        if control::migrate_legacy_msg_key(&mut settings) {
            let _ = config::save_settings(&settings);
        }
        // Seed HOME's project list with the open folder when it is not there yet.
        if crate::folder::seed_known_from_cwd(
            &mut settings.known_dirs,
            &settings.last_cwd,
            crate::folder::known_now(),
        ) {
            let _ = config::save_settings(&settings);
        }
        theme::set_theme(&settings.theme);
        crate::scale::set_current(settings.ui_scale);
        // Enforce the account login limits before showing any profile.
        let enforced = crate::account_limits::enforce_cli(&settings, &[false; MAX_PROFILES]);
        if enforced.changed() {
            bd_log!(
                info,
                "accounts",
                "login limits: held [{}] restored [{}]",
                crate::account_limits::slot_list(&enforced.held),
                crate::account_limits::slot_list(&enforced.restored)
            );
        }
        let profiles = config::detect_profiles(&settings);
        // Remembered window, last screen, and active tab (dev hooks can override).
        let saved_ui = ui_state::load_ui_state();
        // Tabs that were running at the last clean exit; offered on the Deck.
        let restore_offer = restore::load();
        let start_nav = if settings.one_ui {
            Nav::Workbench
        } else {
            Nav::from_key(&saved_ui.screen).unwrap_or(Nav::Workbench)
        };
        let mut start_tab = saved_ui.tab.min(MAX_CHAT_TABS - 1);
        // On launch, prefer a signed-in account over a signed-out or held one
        // so the first screen is ready to use (any slot can still be opened).
        if !profiles
            .get(tab_account(start_tab))
            .is_some_and(|p| p.logged_in)
            && let Some(first) =
                (0..MAX_PROFILES).find(|a| profiles.get(*a).is_some_and(|p| p.logged_in))
        {
            start_tab = first;
        }
        // Start the background scan worker. The first frame opens before any chat
        // folder or SQLite database is read; the tick loop applies the first result.
        let scan = ScanEngine::start();
        scan.request(ScanRequest {
            profiles: profiles.clone(),
            full: true,
            live: Vec::new(),
            hidden: Vec::new(),
        });
        // Restore any prompt/notes drafts before the UI is built. Drafts are
        // cleared only after a successful send, so nothing is lost on restart.
        let saved_drafts = crate::drafts::recover();
        let mut inputs: HashMap<&'static str, InputState> = HashMap::new();
        for id in INPUT_IDS {
            let text = match id {
                "cwd" | "codepath" => {
                    if !settings.last_cwd.trim().is_empty() {
                        settings.last_cwd.clone()
                    } else {
                        config::default_cwd()
                    }
                }
                "machine" => settings.machine_name.clone(),
                "port" => settings.fleet_port.to_string(),
                _ if id.starts_with("profile") => id[7..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| settings.profile_names.get(i).cloned())
                    .unwrap_or_default(),
                _ if id.starts_with("slot") => id[4..]
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| settings.provider_slots.get(i))
                    .map(|s| {
                        if s.provider == crate::providers::ProviderId::LocalByok {
                            s.command_override.clone()
                        } else {
                            s.model_preference.clone()
                        }
                    })
                    .unwrap_or_default(),
                _ if is_draft_input(id) => saved_drafts
                    .get(id)
                    .map(|d| d.text.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            inputs.insert(
                id,
                InputState {
                    text,
                    focus: cx.focus_handle(),
                },
            );
        }
        let peers = PeerPoller::start();
        peers.set_peers(settings.peers.clone());
        let control = Control::start();
        let notify_prefs = notify_prefs_from_settings(&settings);
        let prompt_queues = crate::queue::load(
            &config::buffdeck_home().join(crate::queue::QUEUE_FILE),
            MAX_CHAT_TABS,
        );
        let queue_recovery =
            crate::queue::load_recovery(&config::buffdeck_home().join(crate::queue::RECOVERY_FILE));
        let next_recovery_batch = queue_recovery
            .iter()
            .map(|e| e.batch)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        let a2a_first = Arc::new(crate::a2a::load());
        let notice_toast =
            cx.new(|_| crate::notice_toast::NoticeToastView::new(settings.reduce_motion));
        let mut app = Self {
            settings,
            profiles,
            chats: Arc::new(Vec::new()),
            desktop: Arc::new(crate::desktop::DesktopData::default()),
            stats: Arc::new(StatsSummary::default()),
            scanning: true,
            scan,
            scan_chats_rev: 0,
            scan_desktop_rev: 0,
            desktop_primed: false,
            desktop_feed: VecDeque::new(),
            desktop_unseen: HashSet::new(),
            deck_desktop_open: true,
            scan_live_ticket: 0,
            live_inflight: [0; MAX_CHAT_TABS],
            nav: start_nav,
            one: crate::views_one::OneUi::default(),
            one_fallback: Default::default(),
            buffy_last_ms: 0,
            buffy_write_ms: 0,
            buffy_cmd_stamp: (0, 0),
            buffy_outbox_stamp: (0, 0),
            buffy_ui_sig: String::new(),
            wake: crate::app::wake::AppWake::new(),
            sessions: std::array::from_fn(|_| None),
            live: std::array::from_fn(|_| None),
            incognito_tabs: Default::default(),
            active_tab: Some(start_tab),
            account_last_tab: std::array::from_fn(|i| {
                if tab_account(start_tab) == i {
                    start_tab
                } else {
                    i
                }
            }),
            brain_open: false,
            brain_pending: VecDeque::new(),
            prompt_queues,
            queue_ui: Default::default(),
            prompts_ui: Default::default(),
            visual_ui: Default::default(),
            snapshot_ui: std::array::from_fn(|_| Default::default()),
            code_ui: Default::default(),
            wb_ui: crate::views_workbench::WorkbenchUi::new(cx.focus_handle()),
            plan_ui: crate::plan::PlanUi::default(),
            draft_last_error: String::new(),
            draft_pending: Vec::new(),
            draft_flush_at: None,
            queue_recovery,
            next_recovery_batch,
            last_queue_status_ms: 0,
            night_on: false,
            night_started_ms: 0,
            night_wake_at: 0,
            night_restarts: 0,
            auto_dispatch_next_ms: 0,
            autonomy_on: false,
            autonomy_started_ms: 0,
            autonomy_last_action: String::new(),
            autonomy_goal_template: String::new(),
            autonomy_board_filter: Default::default(),
            autonomy_needs_seen: HashSet::new(),
            autonomy_needs_armed: false,
            autonomy_runs: 0,
            incognito_dev_logged: false,
            night_sched_try_ms: 0,
            autonomy_sched_owned: false,
            autonomy_sched_try_ms: 0,
            autonomy_sched_suppressed: false,
            autonomy_cap_block: String::new(),
            autonomy_cap_notified: String::new(),
            night_inhibit: None,
            nav_more_open: false,
            morning_dismissed: false,
            settings_advanced: false,
            account_logout_armed: None,
            accounts_logout_all_armed: false,
            brain_away: false,
            brain_sleeping: false,
            brain_ticks: 0,
            brain_quota_hits: 0,
            brain_seen_tasks: 0,
            brain_seen_mail: 0,
            brain_seen_bus: 0,
            brain_seen_rev: 0,
            brain_failover_count: 0,
            night_end_reason: String::new(),
            task_lease_check_ms: 0,
            brain_next_tick_ms: 0,
            brain_last_prompt_ms: 0,
            brain_auto_started: false,
            brain_last_note: String::new(),
            brain_status_ms: 0,
            want_grid: (36, 112),
            cell_w,
            inputs,
            focus_root: cx.focus_handle(),
            term_focus: std::array::from_fn(|_| cx.focus_handle()),
            code_term_focus: cx.focus_handle(),
            focused_term: None,
            nudge_open: false,
            edit_layout: false,
            dragging_divider: false,
            history_selected: None,
            control,
            routes: Routes::default(),
            routes_rev: 0,
            msg_target_synced: (u64::MAX, None),
            last_teams_sync_ms: 0,
            peers,
            peer_states: Vec::new(),
            fleet_server: None,
            fleet_server_port: 0,
            fleet_error: None,
            own_snapshot: None,
            last_snapshot_ms: 0,
            last_history_scan_ms: now_ms(),
            last_profiles_refresh_ms: now_ms(),
            login_auto: std::array::from_fn(|_| crate::login::LoginAuto::default()),
            newproj_open: false,
            newproj_checks: None,
            newproj_checked_input: String::new(),
            newproj_error: None,
            newproj_full: false,
            newproj_confirm_warn: false,
            project_result: Arc::new(Mutex::new(None)),
            project_inflight: false,
            #[cfg(debug_assertions)]
            dev_chat_send_at: 0,
            #[cfg(debug_assertions)]
            dev_chat_undo: false,
            #[cfg(debug_assertions)]
            dev_chat_undo_delay_ms: 0,
            #[cfg(debug_assertions)]
            dev_chat_undo_slot: None,
            #[cfg(debug_assertions)]
            dev_chat_undo_at: 0,
            last_peers_copy_ms: 0,
            last_discovery_ms: 0,
            last_auto_pair_ms: 0,
            auto_pair_msg: Arc::new(Mutex::new(AutoPairState::default())),
            auto_pair_try: HashMap::new(),
            mail_unread: Vec::new(),
            last_mail_counts_ms: 0,
            toast: None,
            needs: crate::needs_you::NeedsState::default(),
            needs_task_stats: crate::needs_you::TaskStats::default(),
            needs_last_scan_ms: 0,
            needs_sig: String::new(),
            notice_last_scan_ms: 0,
            notice_watch: crate::notices::NoticeWatch::default(),
            notice_toast,
            dashboard: Default::default(),
            phone_session: None,
            needs_answer_to: None,
            needs_answer_draft: String::new(),
            workers_refresh_ms: 0,
            pc_status_refresh_ms: 0,
            agents_state_text: String::new(),
            agent_view_text: String::new(),
            agents_selected: None,
            workers_send_to: None,
            workers_draft: String::new(),
            workers_selected: None,
            window_title_last: String::new(),
            cli_install_msg: Arc::new(Mutex::new(None)),
            cli_installing: Arc::new(AtomicBool::new(false)),
            cli_seen_msg: None,
            last_minute: u32::MAX,
            last_msg_rev: 0,
            msg_target: None,
            msg_wait: None,
            msg_job: 0,
            msg_done: Arc::new(Mutex::new(HashMap::new())),
            msg_reply: None,
            history_selected_tools_only: false,
            messages_selected: None,
            messages_broadcast: None,
            messages_state: "all".into(),
            messages_clear_armed: false,
            memory_forget_armed: None,
            window_rect: None,
            ui_saved: saved_ui,
            ui_pending: None,
            bounds_sub: None,
            quit_sub: None,
            restore_offer,
            shut_down: false,
            ui_dev_nav: false,
            ui_dev_tab: false,
            window_active: window.is_window_active(),
            activation_sub: None,
            notify_prefs,
            notifications: EventLog::new(),
            bell_open: false,
            seen_answered: HashSet::new(),
            seen_dropped: HashSet::new(),
            peer_online: HashMap::new(),
            palette_open: false,
            palette_query: String::new(),
            palette_sel: 0,
            palette_focus: cx.focus_handle(),
            palette_prev_focus: None,
            shortcuts_open: false,
            shortcuts_prev_focus: None,
            shortcut_capture: None,
            term_ui: Default::default(),
            factory_tick: Default::default(),
            panel_ui: Default::default(),
            history_ui: Default::default(),
            stats_ui: Default::default(),
            settings_ui: Default::default(),
            fleet_ui: Default::default(),
            msg_ui: Default::default(),
            a2a: a2a_first,
            a2a_ui: Default::default(),
            a2a_busy: false,
            a2a_result: Arc::new(Mutex::new(None)),
            a2a_refresh: Arc::new(Mutex::new(None)),
            a2a_inflight: false,
            a2a_next_refresh_ms: 0,
            stats_days: 14,
            desk_result: Arc::new(Mutex::new(None)),
            desk_inflight: false,
        };
        app.needs.load_answered();
        app.record_window_bounds(window);
        app.seed_notify_seen();
        app.bounds_sub = Some(cx.observe_window_bounds(window, |this, window, _cx| {
            this.record_window_bounds(window);
            this.wake.notify();
        }));
        app.activation_sub = Some(cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            this.wake.notify_full();
            cx.notify();
        }));
        // Closing the window quits the app; run the shared shutdown path first.
        app.quit_sub = Some(cx.on_app_quit(|this: &mut Self, _cx: &mut Context<Self>| {
            this.shutdown();
            async {}
        }));
        app.sync_fleet_server();
        // Windows tray icon option: start it now so early notices can use it.
        crate::tray::set_enabled(app.settings.notify_tray);
        // Drawn notice toast: one borderless no-focus window in this process.
        // Needs-you toasts always use this drawn card path, so the window is
        // opened for both notice settings; it stays hidden while no card is up.
        crate::notice_toast::open_window(app.notice_toast.clone(), cx);
        // Start this PC's listed tools once, inside the existing startup path.
        crate::tools::start_on_launch(app.settings.start_tools_on_launch);
        // If the scan thread could not start (rare: thread limit), fall back to
        // one synchronous scan so history and desktop data still load.
        if !app.scan.is_alive() {
            app.desktop = Arc::new(crate::desktop::scan());
            app.chats = Arc::new(crate::desktop::merged_chats(&app.profiles, &app.desktop));
            app.stats = Arc::new(crate::stats::compute_stats(&app.chats, 14));
            app.scanning = false;
        }
        app.rebuild_snapshot();
        app.publish_queue_status();

        // Debug-build test hooks (ignored in release builds).
        #[cfg(debug_assertions)]
        {
            if std::env::var("BUFFDECK_DEV_EDIT").ok().as_deref() == Some("1") {
                app.settings.layout.right_open = true;
                app.edit_layout = true;
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_START") {
                for slot in 0..MAX_PROFILES {
                    let want = v == "both" || v == "all" || v.parse::<usize>().ok() == Some(slot);
                    if want {
                        app.active_tab = Some(slot);
                        app.start_session(slot, None, window, cx);
                    }
                }
            }
            // BUFFDECK_DEV_EXTRA=<n> opens n extra chats in the active account (e2e/render).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_EXTRA") {
                let n = v.parse::<usize>().unwrap_or(1).min(EXTRA_CHAT_TABS);
                for _ in 0..n {
                    app.new_chat_in_active_account(None, window, cx);
                }
            }
            // BUFFDECK_DEV_INCOGNITO=1 opens one incognito chat at launch (e2e).
            if std::env::var("BUFFDECK_DEV_INCOGNITO").ok().as_deref() == Some("1") {
                app.new_incognito_chat(window, cx);
            }
            // BUFFDECK_DEV_BRAIN=1 opens the Brain dialog (render check).
            if std::env::var("BUFFDECK_DEV_BRAIN").ok().as_deref() == Some("1") {
                app.open_brain_dialog(window, cx);
                if let Ok(t) = std::env::var("BUFFDECK_DEV_BRAIN_TEXT") {
                    app.set_input_text("braintell", t);
                }
            }
            if std::env::var("BUFFDECK_DEV_FLOCK").ok().as_deref() == Some("1") {
                app.one.flock_return = crate::views_one::OneScreen::Home;
                app.one.flock_live = true;
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_THEME")
                && !v.is_empty()
            {
                app.apply_theme(&v, cx);
            }
            if let Ok(v) = std::env::var("BUFFDECK_DEV_NAV") {
                app.nav = match v.as_str() {
                    "code" | "workspace" => Nav::Code,
                    "fleet" => Nav::Fleet,
                    "a2a" | "agents" => Nav::A2a,
                    "stats" => Nav::Stats,
                    "history" => Nav::History,
                    "settings" => Nav::Settings,
                    "messages" => Nav::Messages,
                    "prompts" => Nav::Prompts,
                    "visual" => Nav::Visual,
                    "workbench" | "wb" => Nav::Workbench,
                    _ => Nav::Deck,
                };
            }
            // BUFFDECK_DEV_SETTINGS_ADV=1 opens the advanced CONFIG cards.
            if std::env::var("BUFFDECK_DEV_SETTINGS_ADV").ok().as_deref() == Some("1") {
                app.settings_advanced = true;
            }
            // BUFFDECK_DEV_KEYMAP_REMAP="action=key" applies one shortcut
            // remap at startup and logs the result (e2e). Debug builds only.
            if let Ok(spec) = std::env::var("BUFFDECK_DEV_KEYMAP_REMAP") {
                let (action, key) = spec.split_once('=').unwrap_or((spec.as_str(), ""));
                let res = crate::keymap::set_key(action.trim(), key.trim());
                let (ok, err) = match &res {
                    Ok(()) => (true, String::new()),
                    Err(e) => (false, e.clone()),
                };
                bd_log!(
                    info,
                    "keys",
                    "dev keymap evidence: action={} key={} ok={} err={}",
                    action.trim(),
                    key.trim(),
                    ok,
                    one_line(&err, 100)
                );
            }
            // BUFFDECK_DEV_WB_ASK=1 opens the hosted helper pane (render check).
            if std::env::var("BUFFDECK_DEV_WB_ASK").ok().as_deref() == Some("1") {
                app.wb_ui.hosted_open = true;
            }
            // BUFFDECK_DEV_HANDOFF=<id> presses Use in Freebuff on one handoff
            // at startup (e2e: opens VISUAL → CHAT with the text in the
            // Freebuff composer; the human still presses Enter to send).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_HANDOFF") {
                let id = v.trim().to_string();
                if !id.is_empty() {
                    app.wb_handoff_use(&id, window, cx);
                }
            }
            // BUFFDECK_DEV_HANDOFF_FC=<id> presses Use in freecode on one
            // handoff at startup (e2e: starts the freecode CLI in a WORKBENCH
            // terminal tab and types the handoff text without Enter).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_HANDOFF_FC") {
                let id = v.trim().to_string();
                if !id.is_empty() {
                    app.wb_handoff_use_freecode(&id, window, cx);
                }
            }
            // BUFFDECK_DEV_FREECODE=1 opens the freecode interactive CLI
            // terminal tab at startup (CORE-9; smoke check for the real CLI).
            if std::env::var("BUFFDECK_DEV_FREECODE").ok().as_deref() == Some("1") {
                app.wb_launch_freecode(window, cx);
            }
            // BUFFDECK_DEV_WB_FLOW=<step> runs one WORKFLOW action at startup
            // (e2e: the Flowkit prompt loads into a fresh Freebuff composer).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_WB_FLOW") {
                let step = v.trim().to_string();
                if !step.is_empty() {
                    if let Ok(arg) = std::env::var("BUFFDECK_DEV_WB_FLOW_ARG") {
                        let arg = arg.trim().to_string();
                        if !arg.is_empty() {
                            app.set_input_text("wbflow", arg);
                        }
                    }
                    // Go through the action registry so the e2e run covers
                    // the same dispatch path as a palette or strip click.
                    let id = format!("flow-{}", step.to_ascii_lowercase());
                    app.run_action(&id, window, cx);
                }
            }
            // BUFFDECK_DEV_PICK=desktop is applied when the first scan result lands.
            // "target|text": send one message from the INSPECT message box at startup.
            if let Ok(v) = std::env::var("BUFFDECK_DEV_MSG")
                && let Some((target, text)) = v.split_once('|')
            {
                app.msg_target = Some(target.to_string());
                app.set_input_text("msg", text.to_string());
                app.send_ui_message(window, cx);
            }
            // BUFFDECK_DEV_RESTORE=1 clicks RESTORE SESSION on launch (e2e).
            if std::env::var("BUFFDECK_DEV_RESTORE").ok().as_deref() == Some("1") {
                app.restore_session(window, cx);
            }
            // BUFFDECK_DEV_NEWPROJ=<name> opens the New Project dialog (render check).
            if let Ok(v) = std::env::var("BUFFDECK_DEV_NEWPROJ") {
                app.newproj_open = true;
                let name = v.trim().to_string();
                if !name.is_empty() {
                    app.set_input_text("newprojname", name);
                    app.focus_input("newprojname", window, cx);
                }
            }
            // BUFFDECK_DEV_QUEUE=1 opens the PROMPT QUEUE panel (render check).
            if std::env::var("BUFFDECK_DEV_QUEUE").ok().as_deref() == Some("1") {
                app.show_queue_panel();
            }
            if let Ok(t) = std::env::var("BUFFDECK_DEV_QUEUE_TEXT") {
                app.set_input_text("queue", t);
            }
            if std::env::var("BUFFDECK_DEV_QUEUE_FIX").ok().as_deref() == Some("1") {
                app.queue_fix_composer(cx);
            }
            // BUFFDECK_DEV_VISUAL_CHAT=1 opens VISUAL in CHAT mode (render check).
            if std::env::var("BUFFDECK_DEV_VISUAL_CHAT").ok().as_deref() == Some("1") {
                app.nav = Nav::Visual;
                app.visual_ui.mode = crate::views_overview::VisualMode::Chat;
                let tab = (0..MAX_PROFILES)
                    .find(|slot| app.live[*slot].is_some())
                    .unwrap_or(0);
                app.visual_ui.selected_tab = Some(tab);
                app.active_tab = Some(tab);
                app.visual_ui.chat_seen_len = usize::MAX;
                if let Ok(t) = std::env::var("BUFFDECK_DEV_CHAT_TEXT") {
                    app.set_input_text("chat", t);
                }
                // Render check with a real transcript: send one prompt through
                // the graphical composer to the fake CLI at startup.
                if std::env::var("BUFFDECK_DEV_CHAT_SEND").ok().as_deref() == Some("1") {
                    app.chat_submit(window, cx);
                }
                // Delayed variant waits for the fake CLI to be ready, so the
                // turn writes chat-messages.json and the transcript renders.
                if let Ok(ms) = std::env::var("BUFFDECK_DEV_CHAT_SEND_MS") {
                    let ms = ms.parse::<u64>().unwrap_or(900);
                    app.dev_chat_send_at = now_ms() + ms as i64;
                }
            }
            // BUFFDECK_DEV_CHAT_UNDO=1 runs UNDO TURN on the next finalized
            // turn snapshot after BUFFDECK_DEV_CHAT_UNDO_DELAY_MS (e2e).
            if std::env::var("BUFFDECK_DEV_CHAT_UNDO").ok().as_deref() == Some("1") {
                app.dev_chat_undo = true;
                app.dev_chat_undo_delay_ms = std::env::var("BUFFDECK_DEV_CHAT_UNDO_DELAY_MS")
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
            }
            // BUFFDECK_DEV_NOTIFY=1 sends one desktop notice at startup (e2e:
            // checks the tray balloon path when Settings.notify_tray is on).
            if std::env::var("BUFFDECK_DEV_NOTIFY").ok().as_deref() == Some("1") {
                crate::notify::notify("BuffDeck · Test notice", "Tray icon notice from e2e");
                bd_log!(
                    info,
                    "notify",
                    "dev notify evidence: sent tray={}",
                    crate::tray::is_active()
                );
            }
        }
        // A crash in the last run left a marker: tell the user where the log is.
        if let Some(crash) = log::take_crash_marker() {
            log::log_line(
                log::Level::Info,
                "app",
                &format!("previous run ended after a crash: {}", crash),
            );
            app.toast(
                format!(
                    "BuffDeck closed after a crash · log: {}",
                    log::log_path().display()
                ),
                pal().rose,
            );
        }
        bd_log!(info, "app", "BuffDeck {} window opened", config::VERSION);
        // Start with keyboard focus on the root so global shortcuts work at once.
        window.focus(&app.focus_root, cx);
        // Dev hooks must not be saved back as the remembered screen/tab.
        app.ui_dev_tab = app.active_tab != Some(start_tab);
        #[cfg(debug_assertions)]
        {
            app.ui_dev_nav = std::env::var("BUFFDECK_DEV_NAV").is_ok()
                || std::env::var("BUFFDECK_DEV_VISUAL_CHAT").ok().as_deref() == Some("1")
                || std::env::var("BUFFDECK_DEV_WB_ASK").is_ok()
                || std::env::var("BUFFDECK_DEV_WB_FLOW").is_ok()
                || std::env::var("BUFFDECK_DEV_HANDOFF_FC").is_ok()
                || std::env::var("BUFFDECK_DEV_FREECODE").is_ok();
        }

        // Background tick loop: event-driven. Wakes come from the data-folder
        // watcher, the control server, background results and window events;
        // one timer thread holds the next deadline (the active cadence while
        // busy, or only the clock minute while idle).
        let wake = app.wake.clone();
        app.control.set_tick_waker(wake.clone());
        app.peers.set_waker(wake.clone());
        app.scan.set_waker(wake.clone());
        crate::app::wake::spawn_watcher(wake.clone());
        cx.spawn(async move |this, cx| {
            // Let the first frame paint before the first tick (same start-up
            // parity as the old timer loop); background wakes that land during
            // boot stay folded into that first tick.
            let first_ms = match this.update(cx, |this, cx| this.tick_wait_ms(cx)) {
                Ok(v) => v,
                Err(_) => return,
            };
            if first_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(first_ms))
                    .await;
            }
            let _ = wake.take();
            if this
                .update(cx, |this, cx| this.tick_on_wake(false, cx))
                .is_err()
            {
                return;
            }
            // One named timer thread waits for the current deadline. New
            // deadlines replace it through the condvar, so idle creates no
            // threads and does not wake the UI thread except at the minute.
            let timer_state = std::sync::Arc::new((
                std::sync::Mutex::new((0u64, None::<std::time::Instant>)),
                std::sync::Condvar::new(),
            ));
            {
                let timer_state = timer_state.clone();
                let w = wake.clone();
                let _ = std::thread::Builder::new()
                    .name("buffdeck-timer".into())
                    .spawn(move || {
                        let (lock, cv) = &*timer_state;
                        let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            let Some(deadline) = g.1 else {
                                g = cv.wait(g).unwrap_or_else(|e| e.into_inner());
                                continue;
                            };
                            let tick_gen = g.0;
                            let now = std::time::Instant::now();
                            if now < deadline {
                                let (ng, _) = cv
                                    .wait_timeout(g, deadline - now)
                                    .unwrap_or_else(|e| e.into_inner());
                                g = ng;
                                continue;
                            }
                            if g.0 == tick_gen && g.1 == Some(deadline) {
                                g.1 = None;
                                drop(g);
                                w.notify();
                                g = lock.lock().unwrap_or_else(|e| e.into_inner());
                            }
                        }
                    });
            }
            loop {
                let wait_ms = match this.update(cx, |this, cx| this.tick_wait_ms(cx)) {
                    Ok(v) => v,
                    Err(_) => break,
                };
                {
                    let (lock, cv) = &*timer_state;
                    let mut g = lock.lock().unwrap_or_else(|e| e.into_inner());
                    g.0 = g.0.wrapping_add(1);
                    g.1 = (wait_ms > 0)
                        .then(|| std::time::Instant::now() + Duration::from_millis(wait_ms));
                    cv.notify_all();
                }
                let full = wake.wait().await;
                if this
                    .update(cx, |this, cx| this.tick_on_wake(full, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        // Live command door: one foreground task waits for HTTP commands and
        // runs each one on the UI thread at once (no polling, no 15 s loop).
        let live = app.control.live.clone();
        live.set_active(true);
        cx.spawn(async move |this, cx| {
            loop {
                let (text, reply) = live.next().await;
                let out = this.update(cx, |this, cx| this.live_command(&text, cx));
                match out {
                    Ok(reply_out) => {
                        let _ = reply.send(reply_out);
                    }
                    Err(_) => {
                        live.set_active(false);
                        let _ = reply.send(crate::control::LiveReply {
                            ok: false,
                            line: String::new(),
                            answer: None,
                            error: Some("BuffDeck is closing".to_string()),
                        });
                        break;
                    }
                }
            }
        })
        .detach();
        app
    }
}
