//! `buffdeck-msg accounts`: read-only text view of Freebuff accounts and their
//! projects by PC. Works while BuffDeck is closed.

use crate::account_projects::{AccountProjectsView, short_id};

const HELP: &str = "\
accounts - Freebuff accounts and their projects by PC

Usage:
  buffdeck-msg accounts        Show every Freebuff account with its projects and PC

Read-only. Owner IDs come from Freebuff Desktop state.json on each PC; peer
projects come from cached BuffDeck workspace indexes. Works with BuffDeck closed.
";

fn print_view(view: &AccountProjectsView) {
    let total: usize = view.groups.iter().map(|g| g.projects.len()).sum();
    if view.groups.is_empty() {
        println!("No Freebuff account projects found.");
        return;
    }
    println!(
        "{} Freebuff account(s) · {} project(s)",
        view.groups.len(),
        total
    );
    for g in &view.groups {
        println!();
        println!(
            "{}  [{}]  {} project(s)",
            g.label,
            short_id(&g.account_id),
            g.projects.len()
        );
        let mut last_pc = String::new();
        for item in &g.projects {
            let pc = if item.pc.trim().is_empty() {
                "unknown PC".to_string()
            } else {
                item.pc.trim().to_string()
            };
            if !last_pc.eq_ignore_ascii_case(&pc) {
                last_pc = pc.clone();
                let count = g
                    .projects
                    .iter()
                    .filter(|x| x.pc.trim().eq_ignore_ascii_case(pc.as_str()))
                    .count();
                println!(
                    "  {} · {} project(s) · {}",
                    pc,
                    count,
                    if item.remote {
                        "cached peer"
                    } else {
                        "this PC"
                    }
                );
            }
            println!("    {:<28} {}", item.name, item.path);
        }
    }
}

pub fn accounts_cli(args: &[String]) -> i32 {
    if args
        .iter()
        .any(|a| a == "-h" || a == "--help" || a == "help")
    {
        println!("{HELP}");
        return 0;
    }
    let now = crate::util::now_ms();
    let view = crate::account_projects::load_view(now);
    print_view(&view);
    0
}
