//! `buffdeck-msg team ...`: teams stored in settings.json.

use crate::teams;

/// `buffdeck-msg team list|add|rm`: teams live in settings.json.
pub(super) fn team_cli(args: &[String]) -> i32 {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
    let mut settings = crate::config::load_settings();
    match sub {
        "list" | "ls" => {
            println!("{}", teams::team_list_text(&settings.teams));
            0
        }
        "add" | "set" => {
            let Some(name) = args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg team add <name> <targets>");
                return 1;
            };
            let targets = teams::parse_target_list(&args[2..].join(" "));
            let team = match teams::validate_team(name, &targets) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("buffdeck-msg: {}", e);
                    return 1;
                }
            };
            if let Err(e) = teams::add_team(&mut settings.teams, team) {
                eprintln!("buffdeck-msg: {}", e);
                return 1;
            }
            if let Err(e) = crate::config::save_settings(&settings) {
                eprintln!("buffdeck-msg: could not save settings: {}", e);
                return 1;
            }
            if let Some(t) = settings.teams.last() {
                println!("@{} = {}", t.name, t.targets.join(","));
            }
            0
        }
        "rm" | "remove" | "del" => {
            let Some(name) = args.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                eprintln!("buffdeck-msg: usage: buffdeck-msg team rm <name>");
                return 1;
            };
            let normalized = teams::normalize_name(name);
            if !teams::remove_team(&mut settings.teams, name) {
                eprintln!("buffdeck-msg: unknown team @{}", normalized);
                return 1;
            }
            if let Err(e) = crate::config::save_settings(&settings) {
                eprintln!("buffdeck-msg: could not save settings: {}", e);
                return 1;
            }
            println!("removed @{}", normalized);
            0
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown team command '{}' (use list|add|rm)",
                other
            );
            1
        }
    }
}
