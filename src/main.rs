mod app;
mod charts;
mod config;
mod control;
mod desktop;
mod fleet;
mod history;
mod msg_cli;
mod pty_session;
mod stats;
mod theme;
mod util;
mod views_common;
mod views_deck;
mod views_fleet;
mod views_history;
mod views_settings;
mod views_stats;
mod widgets;

use gpui_kit::*;

fn fleet_json() {
    let settings = config::load_settings();
    let profiles = config::detect_profiles(&settings);
    let desktop = desktop::scan();
    let chats = desktop::merged_chats(&profiles, &desktop);
    let stats = stats::compute_stats(&chats, 14);
    let live: Vec<Option<fleet::LiveSnapshot>> = (0..config::MAX_PROFILES).map(|_| None).collect();
    let snap = fleet::build_snapshot(&settings, &profiles, &chats, &stats, &live, desktop::fleet_snapshot(&desktop));
    println!("{}", serde_json::to_string_pretty(&snap).unwrap_or_default());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--fleet-json") {
        fleet_json();
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("msg") {
        let code = msg_cli::cli(&args[2..]);
        std::process::exit(code);
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            let bounds = Bounds {
                origin: point(px(70.), px(48.)),
                size: size(px(1520.), px(950.)),
            };
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("BuffDeck".into()),
                    ..Default::default()
                }),
                app_id: Some("buffdeck".into()),
                is_resizable: true,
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| app::AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
