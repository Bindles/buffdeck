mod a2a;
mod account_limits;
mod account_projects;
mod actions;
mod agent_mesh;
mod agent_stats;
mod agent_view;
mod app;
mod attachments;
mod autonomy;
mod autopilot;
mod backup;
mod board;
mod brain;
mod budgets;
mod buffy_agent;
mod buffy_ctl;
mod build;
mod bus;
mod charts;
mod chat_activity;
mod checks;
mod claims;
mod cli_release;
mod code;
mod compare;
mod computer;
mod config;
mod control;
mod dashboard;
mod desktop;
mod desktop_pane;
mod digest;
mod drafts;
mod effort;
mod engine;
mod factory;
mod fallback;
pub mod finish;
mod fleet;
mod fleet_core;
mod flock_live;
mod flock_state;
mod flowkit;
mod folder;
mod freebuff_queue;
mod freecode;
mod freecode_queue;
mod goal_templates;
mod handoff;
mod history;
mod history_meta;
mod instance;
mod keymap;
mod log;
mod login;
mod mail;
mod mailbox;
mod mcp;
mod memory;
mod msg_cli;
mod needs_you;
mod night;
mod notice_toast;
mod notices;
mod notify;
mod onboarding;
mod one;
mod panel;
mod pc_status;
mod peers;
mod phone;
mod phone_web;
mod plan;
mod platform;
mod preview;
#[cfg(not(windows))]
mod proc_stat;
mod project;
mod project_index;
mod prompts;
mod providers;
mod pty_session;
mod queue;
mod restore;
mod rules;
mod scale;
mod scan;
mod scan_bench;
mod side_agents;
mod snapshots;
mod spellfix;
mod stats;
mod studio;
mod team;
mod teams;
mod templates;
mod terminal_buffer;
mod theme;
mod threads;
mod toolcall;
mod tools;
mod tray;
mod ui_state;
mod uptime;
mod usage;
mod use_pc;
mod util;
mod views_a2a;
mod views_accounts;
mod views_autonomy;
mod views_chat;
mod views_chat_activity;
mod views_code;
mod views_common;
mod views_deck;
mod views_fleet;
mod views_freebuff;
mod views_freecode;
mod views_history;
mod views_messages;
mod views_one;
mod views_overview;
mod views_prompts;
mod views_settings;
mod views_stats;
mod views_studio;
mod views_terminal;
mod views_workbench;
mod wake;
mod widgets;
mod workbench;
mod worker_queue;
mod worker_tabs;
mod workers;
mod workspace_sync;
mod xpc;

use gpui_kit::*;

// Embed only the icons the UI uses instead of the full 1830-icon catalog.
gpui_kit::assets::icon_assets!(
    BuffDeckAssets,
    [
        ArrowRight,
        Bed,
        Bell,
        BellDot,
        Bot,
        ChartPie,
        Check,
        ChevronDown,
        ChevronRight,
        ChevronUp,
        Clock,
        Copy,
        Cpu,
        Crown,
        FileText,
        FolderOpen,
        Inbox,
        MessageSquare,
        Monitor,
        Network,
        PanelRight,
        Pencil,
        Pin,
        Play,
        Plus,
        RotateCcw,
        Search,
        Server,
        Settings,
        Sparkles,
        Terminal,
        WifiOff,
        Wrench,
        X,
    ]
);

fn fleet_json() {
    let settings = config::load_settings();
    let profiles = config::detect_profiles(&settings);
    let desktop = desktop::scan();
    let chats = desktop::merged_chats(&profiles, &desktop);
    let stats = stats::compute_stats(&chats, 14);
    let live: Vec<Option<fleet::LiveSnapshot>> = (0..config::MAX_PROFILES).map(|_| None).collect();
    let snap = fleet::build_snapshot(
        &settings,
        &profiles,
        &chats,
        &stats,
        &live,
        desktop::fleet_snapshot(&desktop),
    );
    println!(
        "{}",
        serde_json::to_string_pretty(&snap).unwrap_or_default()
    );
}

fn rect_from_bounds(b: Bounds<Pixels>) -> ui_state::WindowRect {
    ui_state::WindowRect {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        w: f32::from(b.size.width),
        h: f32::from(b.size.height),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--version") {
        println!("buffdeck {}", config::VERSION);
        return;
    }
    if args.iter().any(|a| a == "--fleet-json") {
        fleet_json();
        return;
    }
    if args.iter().any(|a| a == "--flock-live-json") {
        let now = util::now_ms();
        let chats = freebuff_queue::scan();
        let live = flock_live::scan(&workers::flock_dir(), &pc_status::live_home(), now, &chats);
        println!(
            "{}",
            serde_json::to_string_pretty(&live.to_json()).unwrap_or_default()
        );
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--desktop-pane") {
        std::process::exit(desktop_pane::cli(&args[2..]));
    }
    if args.get(1).map(|s| s.as_str()) == Some("msg") {
        let code = msg_cli::cli(&args[2..]);
        std::process::exit(code);
    }
    if args.get(1).map(|s| s.as_str()) == Some("ctl") {
        std::process::exit(buffy_ctl::cli(&args[2..]));
    }
    if args.get(1).map(|s| s.as_str()) == Some("agent") {
        std::process::exit(buffy_agent::cli(&args[2..]));
    }
    if args.get(1).map(|s| s.as_str()) == Some("notice") {
        std::process::exit(notices::cli(&args[2..]));
    }
    if args.get(1).map(|s| s.as_str()) == Some("needs") {
        std::process::exit(needs_you::cli(&args[2..]));
    }
    // Hidden runner of one side agent started by `ctl agents start`.
    if args.get(1).map(|s| s.as_str()) == Some("__side-run") {
        std::process::exit(side_agents::runner_cli(&args[2..]));
    }
    if args.get(1).map(|s| s.as_str()) == Some("--scan-bench") {
        let n = args
            .get(2)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(500);
        std::process::exit(scan_bench::run(n));
    }
    if args.iter().any(|a| a == "--doctor") {
        log::init();
        let rows = checks::run_checks();
        print!("{}", checks::doctor_text(&rows));
        std::process::exit(if checks::healthy(&rows) { 0 } else { 1 });
    }
    log::init();
    // Single instance: a second launch prints the holder PID and exits 0 without
    // touching ctl.env. A stale lock (dead process, reused PID) is replaced.
    let home = config::buffdeck_home();
    let _lock = match instance::acquire(&home) {
        Ok(lock) => Some(lock),
        Err(instance::AcquireError::AlreadyRunning(pid)) => {
            log::log_line(
                log::Level::Info,
                "app",
                &format!("another BuffDeck is already running (pid {})", pid),
            );
            println!("BuffDeck is already running (pid {})", pid);
            return;
        }
        Err(instance::AcquireError::Io(err)) => {
            log::log_line(
                log::Level::Error,
                "app",
                &format!("could not write the instance lock: {}", err),
            );
            eprintln!("buffdeck: could not write the instance lock: {}", err);
            None
        }
    };
    log::log_line(
        log::Level::Info,
        "app",
        &format!(
            "BuffDeck {} starting (pid {})",
            config::VERSION,
            std::process::id()
        ),
    );
    instance::install_signal_handlers();
    gpui_kit::application()
        .with_assets(BuffDeckAssets)
        .run(|cx| {
            // Only BASE widgets are used; skip the unused component library setup.
            gpui_kit::base::init(cx);
            // Restore the saved window bounds fitted to the connected displays.
            let displays: Vec<ui_state::WindowRect> = cx
                .displays()
                .iter()
                .map(|d| rect_from_bounds(d.visible_bounds()))
                .collect();
            let primary = cx
                .primary_display()
                .map(|d| rect_from_bounds(d.visible_bounds()));
            let saved_ui = ui_state::load_ui_state();
            let rect = ui_state::fit_window(
                saved_ui.window,
                &displays,
                primary,
                ui_state::DEFAULT_WINDOW,
            );
            let bounds = Bounds {
                origin: point(px(rect.x), px(rect.y)),
                size: size(px(rect.w), px(rect.h)),
            };
            // BUFFDECK_START_HIDDEN=1 opens the window hidden and unfocused so
            // a background start never puts a window on top or steals focus.
            let start_hidden = std::env::var("BUFFDECK_START_HIDDEN")
                .map(|v| {
                    matches!(
                        v.trim().to_ascii_lowercase().as_str(),
                        "1" | "true" | "yes" | "on"
                    )
                })
                .unwrap_or(false);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("BuffDeck".into()),
                    ..Default::default()
                }),
                app_id: Some("buffdeck".into()),
                is_resizable: true,
                show: !start_hidden,
                focus: !start_hidden,
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                let view = cx.new(|cx| app::AppView::new(window, cx));
                // A close request (window X, compositor kill) runs the shared
                // shutdown path while the view and its tabs still exist.
                let closing = view.clone();
                window.on_window_should_close(cx, move |_window, cx| {
                    closing.update(cx, |app, cx| app.on_window_closing(cx));
                    // The hidden toast window keeps the last-window rule from
                    // firing, so ask the platform to quit explicitly.
                    cx.quit();
                    true
                });
                view
            })
            .detach_and_log_err(cx);
        });
    log::log_line(log::Level::Info, "app", "BuffDeck stopped");
}
