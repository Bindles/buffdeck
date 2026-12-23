//! `buffdeck-msg one ...`: thin-slice checks and directory actions that work
//! with BuffDeck closed.
//!
//! `one walktest <dir> [--json]` · `one board <dir> [--json]` ·
//! `one fallback --dry <text-file> [--json]` (reads the text, sends nothing) ·
//! `one start|open|list|archive|unarchive` on `Settings.known_dirs`.

use crate::board::{COLUMNS, board_from_folder};
use crate::fallback::{
    BlockerAction, FallbackPolicy, PickAction, PickerKey, StopReason, detect_blocker,
    detect_model_picker, pick_fallback, picker_keys,
};
use crate::folder::walktest;
use serde_json::json;

fn json_flag(args: &[String]) -> bool {
    args.iter().any(|a| a == "--json")
}

fn value_args(args: &[String]) -> Vec<&str> {
    args.iter()
        .filter(|a| !a.starts_with("--"))
        .map(|s| s.as_str())
        .collect()
}

fn stop_text(reason: StopReason) -> &'static str {
    match reason {
        StopReason::NoFreeOption => "no_free_option",
        StopReason::TrainingConsentNeeded => "training_consent_needed",
        StopReason::Cooling => "cooling",
        StopReason::Blocked => "blocked",
    }
}

fn key_name(k: PickerKey) -> &'static str {
    match k {
        PickerKey::Up => "Up",
        PickerKey::Down => "Down",
        PickerKey::Enter => "Enter",
        PickerKey::Esc => "Esc",
    }
}

pub(super) fn one_cli(args: &[String]) -> i32 {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    let rest = if args.len() > 1 { &args[1..] } else { &[][..] };
    match sub {
        "walktest" => one_walktest(rest),
        "board" => one_board(rest),
        "fallback" => one_fallback(rest),
        "start" => one_start(rest),
        "open" => one_open(rest),
        "list" => one_list(rest),
        "archive" => one_archive(rest, true),
        "unarchive" => one_archive(rest, false),
        "run" => one_run(rest),
        "help" | "-h" | "--help" | "?" => {
            println!(
                "usage: buffdeck-msg one walktest|board <dir> [--json] | fallback --dry <file> [--json] | start <dir> \"<idea>\" | open|archive|unarchive|run <dir> [--pc <PC>] | list [--all] [--json]"
            );
            0
        }
        other => {
            eprintln!(
                "buffdeck-msg one: unknown command '{}' (try: walktest, board, fallback, start, open, list, archive, unarchive, run)",
                other
            );
            1
        }
    }
}

fn save_one_settings(settings: &crate::config::Settings) -> Result<(), String> {
    crate::config::save_settings(settings).map_err(|e| format!("cannot save settings: {}", e))
}

fn one_start(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(parent) = pos.first() else {
        eprintln!("buffdeck-msg one start: missing <dir>");
        return 1;
    };
    let idea = pos[1..].join(" ");
    if idea.trim().is_empty() {
        eprintln!("buffdeck-msg one start: missing \"<idea>\"");
        return 1;
    }
    let started = match crate::folder::start_project(std::path::Path::new(parent), &idea) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("buffdeck-msg one start: {}", e);
            return 1;
        }
    };
    let mut settings = crate::config::load_settings();
    let dir = match crate::folder::open_known_path(
        &mut settings.known_dirs,
        &started.root,
        crate::folder::known_now(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("buffdeck-msg one start: {}", e);
            return 1;
        }
    };
    settings.last_cwd = dir.root.to_string_lossy().to_string();
    if let Err(e) = save_one_settings(&settings) {
        eprintln!("buffdeck-msg one start: {}", e);
        return 1;
    }
    println!("started {} ({})", dir.name, settings.last_cwd);
    0
}

fn one_open(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(raw) = pos.first() else {
        eprintln!("buffdeck-msg one open: missing <dir>");
        return 1;
    };
    let mut settings = crate::config::load_settings();
    let dir = match crate::folder::open_known_path(
        &mut settings.known_dirs,
        std::path::Path::new(raw),
        crate::folder::known_now(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("buffdeck-msg one open: {}", e);
            return 1;
        }
    };
    settings.last_cwd = dir.root.to_string_lossy().to_string();
    if let Err(e) = save_one_settings(&settings) {
        eprintln!("buffdeck-msg one open: {}", e);
        return 1;
    }
    println!("opened {} ({})", dir.name, settings.last_cwd);
    0
}

fn one_archive(args: &[String], archived: bool) -> i32 {
    let verb = if archived { "archive" } else { "unarchive" };
    let pos = value_args(args);
    let Some(raw) = pos.first() else {
        eprintln!("buffdeck-msg one {}: missing <dir>", verb);
        return 1;
    };
    let mut settings = crate::config::load_settings();
    let dir = match crate::folder::open_known_path(
        &mut settings.known_dirs,
        std::path::Path::new(raw),
        crate::folder::known_now(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("buffdeck-msg one {}: {}", verb, e);
            return 1;
        }
    };
    let root = dir.root.to_string_lossy().to_string();
    crate::folder::set_known_archived(&mut settings.known_dirs, &root, archived);
    if let Err(e) = save_one_settings(&settings) {
        eprintln!("buffdeck-msg one {}: {}", verb, e);
        return 1;
    }
    println!(
        "{} {} ({})",
        if archived { "archived" } else { "unarchived" },
        dir.name,
        root
    );
    0
}

fn one_run(args: &[String]) -> i32 {
    use crate::control::remote::factories::{
        LEASE_TTL_MS, move_home_pc, set_home_pc, this_pc, write_lease,
    };
    let mut pos: Vec<&str> = Vec::new();
    let mut target_pc: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--pc" {
            if i + 1 >= args.len() {
                eprintln!("buffdeck-msg one run: --pc needs a PC name");
                return 1;
            }
            target_pc = Some(args[i + 1].clone());
            i += 2;
            continue;
        }
        if let Some(v) = a.strip_prefix("--pc=") {
            target_pc = Some(v.to_string());
        } else if !a.starts_with("--") {
            pos.push(a.as_str());
        }
        i += 1;
    }
    let Some(raw) = pos.first().copied() else {
        eprintln!("buffdeck-msg one run: missing <dir>");
        return 1;
    };
    let mut settings = crate::config::load_settings();
    let dir = match crate::folder::open_known_path(
        &mut settings.known_dirs,
        std::path::Path::new(raw),
        crate::folder::known_now(),
    ) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("buffdeck-msg one run: {}", e);
            return 1;
        }
    };
    let root = dir.root.to_string_lossy().to_string();
    let this = this_pc(&settings);
    let requested = target_pc
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.to_string());
    let target = requested.clone().unwrap_or_else(|| this.clone());
    let moving = requested.is_some() && !target.eq_ignore_ascii_case(&this);
    if let Some(pc) = requested.as_deref() {
        let moved = if moving {
            move_home_pc(&mut settings, &root, pc, &this)
        } else {
            set_home_pc(&mut settings, &root, pc)
        };
        if let Err(e) = moved {
            eprintln!("buffdeck-msg one run: {}", e);
            return 1;
        }
    }
    if moving {
        if let Err(e) = save_one_settings(&settings) {
            eprintln!("buffdeck-msg one run: {}", e);
            return 1;
        }
        let paired = crate::peers::find_peer(&crate::peers::load_peers(), &target).is_some();
        if paired {
            println!(
                "moved {} to {}; waiting for the signed run call there",
                dir.name, target
            );
        } else {
            println!("runs on {} · offline; waiting (no silent move)", target);
        }
        return 0;
    }
    let now = crate::util::now_ms();
    let lease = match write_lease(std::path::Path::new(&root), &this, now, LEASE_TTL_MS) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("buffdeck-msg one run: {}", e);
            return 1;
        }
    };
    settings.last_cwd = root.clone();
    if let Err(e) = save_one_settings(&settings) {
        eprintln!("buffdeck-msg one run: {}", e);
        return 1;
    }
    println!(
        "running {} on {} (lease until {})",
        dir.name, this, lease.expires_at
    );
    0
}

fn one_list(args: &[String]) -> i32 {
    let s = crate::config::load_settings();
    let all = args.iter().any(|a| a == "--all");
    let listed = crate::folder::list_known(&s.known_dirs, all);
    if json_flag(args) {
        let rows = |v: &[&crate::folder::KnownDir]| -> Vec<serde_json::Value> {
            v.iter()
                .map(|k| {
                    json!({
                        "root": k.root,
                        "name": std::path::Path::new(&k.root)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| k.root.clone()),
                        "last_used": k.last_used,
                        "archived": k.archived,
                    })
                })
                .collect()
        };
        println!(
            "{}",
            json!({
                "active": rows(&listed.active),
                "archived": rows(&listed.archived),
                "missing": rows(&listed.missing),
            })
        );
        return 0;
    }
    let print_rows = |label: &str, v: &[&crate::folder::KnownDir]| {
        if !v.is_empty() && (all || label == "active") {
            println!("{}:", label);
            for k in v {
                println!("  {}  {}", k.root, k.last_used);
            }
        }
    };
    print_rows("active", &listed.active);
    if all {
        print_rows("archived", &listed.archived);
        print_rows("missing", &listed.missing);
    }
    if listed.active.is_empty()
        && (!all || (listed.archived.is_empty() && listed.missing.is_empty()))
    {
        println!("no project folders");
    }
    0
}

fn one_walktest(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(dir) = pos.first() else {
        eprintln!("buffdeck-msg one walktest: missing <dir>");
        return 1;
    };
    let report = walktest(std::path::Path::new(dir));
    if json_flag(args) {
        let checks: Vec<serde_json::Value> = report
            .checks
            .iter()
            .map(|(l, ok)| json!({"label": l, "ok": ok}))
            .collect();
        println!(
            "{}",
            json!({"ok": report.ok, "checks": checks, "report": report.report})
        );
    } else {
        println!("{}", report.report);
    }
    if report.ok { 0 } else { 2 }
}

fn one_board(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(dir) = pos.first() else {
        eprintln!("buffdeck-msg one board: missing <dir>");
        return 1;
    };
    let board = board_from_folder(std::path::Path::new(dir));
    if json_flag(args) {
        let cols: Vec<serde_json::Value> = COLUMNS
            .iter()
            .enumerate()
            .map(|(i, stage)| {
                let ids: Vec<&str> = board.columns[i]
                    .iter()
                    .filter_map(|&ti| board.tickets.get(ti))
                    .map(|t| t.id.as_str())
                    .collect();
                json!({"stage": stage.as_str(), "label": stage.label(), "tickets": ids})
            })
            .collect();
        let needs: Vec<&str> = board
            .needs_you
            .iter()
            .filter_map(|&ti| board.tickets.get(ti))
            .map(|t| t.id.as_str())
            .collect();
        println!(
            "{}",
            json!({"ok": true, "tickets": board.tickets.len(), "columns": cols, "needs_you": needs})
        );
    } else {
        println!(
            "board: {} ticket(s), {} need you",
            board.tickets.len(),
            board.needs_you.len()
        );
        for (i, stage) in COLUMNS.iter().enumerate() {
            println!("  {:<9} {}", stage.label(), board.columns[i].len());
        }
    }
    0
}

fn one_fallback(args: &[String]) -> i32 {
    let pos = value_args(args);
    let Some(file) = pos.first().copied() else {
        eprintln!("buffdeck-msg one fallback: missing --dry <text-file>");
        return 1;
    };
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("buffdeck-msg one fallback: cannot read {}: {}", file, e);
            return 1;
        }
    };
    let picker = detect_model_picker(&text);
    let blocker = if picker.is_none() {
        detect_blocker(&text)
    } else {
        None
    };
    if json_flag(args) {
        match (&picker, &blocker) {
            (Some(p), _) => {
                let policy = FallbackPolicy {
                    current: p.current.clone(),
                    ..Default::default()
                };
                let action = pick_fallback(p, &policy);
                let (action_name, name, index, keys): (
                    &str,
                    Option<&str>,
                    Option<usize>,
                    Vec<&str>,
                ) = match &action {
                    PickAction::Pick { index, name } => (
                        "pick",
                        Some(name.as_str()),
                        Some(*index),
                        picker_keys(p, *index)
                            .iter()
                            .map(|k| key_name(*k))
                            .collect(),
                    ),
                    PickAction::Stop { reason } => (stop_text(*reason), None, None, Vec::new()),
                    PickAction::Wait => ("wait", None, None, Vec::new()),
                };
                println!(
                    "{}",
                    json!({"ok": true, "kind": "picker", "current": p.current, "options": p.options.len(), "action": action_name, "pick": name, "index": index, "keys": keys, "dry": true})
                );
            }
            (None, Some(b)) => {
                let BlockerAction::Reroute = crate::fallback::blocker_action(b);
                println!(
                    "{}",
                    json!({"ok": true, "kind": "blocker", "blocker": "session_busy", "action": "reroute", "auto_take_over": false, "keys": [], "dry": true})
                );
            }
            _ => println!(
                "{}",
                json!({"ok": true, "kind": "none", "action": "wait", "keys": [], "dry": true})
            ),
        }
    } else {
        match (&picker, &blocker) {
            (Some(p), _) => {
                let policy = FallbackPolicy {
                    current: p.current.clone(),
                    ..Default::default()
                };
                match pick_fallback(p, &policy) {
                    PickAction::Pick { name, index } => {
                        let keys: Vec<&str> =
                            picker_keys(p, index).iter().map(|k| key_name(*k)).collect();
                        println!(
                            "picker: current {} -> pick {} (row {}), keys: {}",
                            p.current.as_deref().unwrap_or("?"),
                            name,
                            index,
                            keys.join(" ")
                        );
                        println!("dry run: no keys were sent");
                    }
                    PickAction::Stop { reason } => println!("picker: stop ({})", stop_text(reason)),
                    PickAction::Wait => println!("picker: wait"),
                }
            }
            (None, Some(_)) => println!(
                "blocker: session is busy elsewhere -> reroute to the next crew member (never auto-press take over)"
            ),
            _ => println!("no picker or blocker in this text"),
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fallback::{BlockerKind, keys_bytes};
    use std::path::{Path, PathBuf};

    fn fixture(name: &str) -> String {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("one");
        p.push(name);
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {}", p.display(), e))
    }

    fn fixture_dir(name: &str) -> PathBuf {
        let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        p.push("tests");
        p.push("fixtures");
        p.push("one");
        p.push(name);
        p
    }

    #[test]
    fn demo_app_fixture_passes_the_walk_test() {
        let wt = walktest(&fixture_dir("demo-app"));
        assert!(wt.ok, "{}", wt.report);
        assert_eq!(wt.checks.len(), 5);
    }

    #[test]
    fn demo_app_fixture_board_reads_four_tickets() {
        let b = board_from_folder(&fixture_dir("demo-app"));
        assert_eq!(b.tickets.len(), 4);
        let building = COLUMNS
            .iter()
            .position(|s| *s == crate::board::TicketStage::Building)
            .unwrap();
        assert_eq!(b.columns[building].len(), 1);
        assert_eq!(b.needs_you.len(), 1);
        assert_eq!(b.tickets[b.needs_you[0]].id, "002");
        // Every ticket sits in exactly one column.
        let total: usize = b.columns.iter().map(|c| c.len()).sum();
        assert_eq!(total, 4);
    }

    #[test]
    fn picker_fixture_never_picks_paid_and_steps_to_a_free_row() {
        let text = fixture("picker_freebuff_limit.txt");
        let p = detect_model_picker(&text).expect("picker fixture parses");
        assert_eq!(p.current.as_deref(), Some("Beam 1.0"));
        let sel = p
            .options
            .iter()
            .position(|o| o.selected)
            .expect("selected row");
        assert_eq!(p.options[sel].name, "Beam 1.0");
        let policy = FallbackPolicy {
            current: p.current.clone(),
            ..Default::default()
        };
        let action = pick_fallback(&p, &policy);
        let PickAction::Pick { index, name } = action else {
            panic!("expected a pick, got {:?}", action);
        };
        assert!(!p.options[index].paid);
        assert_ne!(name, "Beam 1.0");
        assert!(p.options.iter().all(|o| !(o.paid && o.name == name)));
        let keys = picker_keys(&p, index);
        assert!(keys.contains(&PickerKey::Enter));
        assert!(!keys_bytes(&keys).is_empty());
    }

    #[test]
    fn session_busy_fixture_is_a_blocker_and_never_a_picker() {
        let text = fixture("picker_session_busy.txt");
        assert!(detect_model_picker(&text).is_none());
        let b = detect_blocker(&text).expect("blocker detected");
        assert_eq!(b.kind, BlockerKind::SessionBusy);
        let BlockerAction::Reroute = crate::fallback::blocker_action(&b);
    }

    #[test]
    fn no_free_and_plain_text_fixtures_behave() {
        let paid = fixture("picker_no_free.txt");
        let p = detect_model_picker(&paid).expect("paid picker parses");
        let policy = FallbackPolicy {
            current: p.current.clone(),
            allow_paid: true,
            ..Default::default()
        };
        assert_eq!(
            pick_fallback(&p, &policy),
            PickAction::Stop {
                reason: StopReason::NoFreeOption
            }
        );
        let plain = fixture("picker_no_picker.txt");
        assert!(detect_model_picker(&plain).is_none());
        assert!(detect_blocker(&plain).is_none());
    }

    fn with_temp_home<R>(tag: &str, f: impl FnOnce(&Path) -> R) -> R {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bd_one_cli_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let out = f(&dir);
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    fn cli_args(args: &[&str]) -> i32 {
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        super::one_cli(&owned)
    }

    #[test]
    fn one_start_creates_project_and_saves_ui_state() {
        with_temp_home("start", |home| {
            let projects = home.join("Projects");
            let code = cli_args(&["start", projects.to_str().unwrap(), "tiny notes app"]);
            assert_eq!(code, 0, "one start must succeed");
            let s = crate::config::load_settings();
            assert!(!s.last_cwd.is_empty());
            let root = std::path::PathBuf::from(&s.last_cwd);
            assert!(
                root.is_dir(),
                "started project must exist: {}",
                root.display()
            );
            assert_eq!(
                root.file_name().and_then(|n| n.to_str()),
                Some("tiny-notes-app")
            );
            assert!(
                s.known_dirs
                    .iter()
                    .any(|k| crate::folder::same_root(&k.root, &s.last_cwd)),
                "started project must be in known_dirs"
            );
            assert_eq!(cli_args(&["list"]), 0);
            assert_eq!(cli_args(&["list", "--all"]), 0);
        });
    }

    #[test]
    fn one_open_and_moved_folder_re_resolves() {
        with_temp_home("open", |home| {
            let old = home.join("old").join("moved-proj");
            std::fs::create_dir_all(&old).unwrap();
            assert_eq!(cli_args(&["open", old.to_str().unwrap()]), 0);
            let s = crate::config::load_settings();
            assert_eq!(s.known_dirs.len(), 1);
            let old_canon = std::fs::canonicalize(&old).unwrap();
            let old_root = crate::platform::strip_win_prefix(old_canon)
                .to_string_lossy()
                .to_string();
            assert!(crate::folder::same_root(&s.last_cwd, &old_root));

            let new = home.join("new").join("moved-proj");
            std::fs::create_dir_all(new.parent().unwrap()).unwrap();
            std::fs::rename(&old, &new).unwrap();
            assert_eq!(cli_args(&["open", new.to_str().unwrap()]), 0);
            let s = crate::config::load_settings();
            assert_eq!(
                s.known_dirs.len(),
                1,
                "moved folder must replace its old row"
            );
            let new_canon = std::fs::canonicalize(&new).unwrap();
            let new_root = crate::platform::strip_win_prefix(new_canon)
                .to_string_lossy()
                .to_string();
            assert!(crate::folder::same_root(&s.last_cwd, &new_root));
            assert!(crate::folder::same_root(&s.known_dirs[0].root, &new_root));
            assert!(!old.exists());

            let missing = home.join("not-there");
            assert_ne!(cli_args(&["open", missing.to_str().unwrap()]), 0);
        });
    }

    #[test]
    fn one_archive_and_unarchive_never_delete_and_list_all_shows_groups() {
        with_temp_home("archive", |home| {
            let active = home.join("active-proj");
            let archived = home.join("archived-proj");
            let missing = home.join("missing-proj");
            for d in [&active, &archived, &missing] {
                std::fs::create_dir_all(d).unwrap();
                assert_eq!(cli_args(&["open", d.to_str().unwrap()]), 0);
            }
            std::fs::remove_dir_all(&missing).unwrap();
            assert_eq!(cli_args(&["archive", archived.to_str().unwrap()]), 0);
            assert!(archived.is_dir(), "archive must never delete the folder");
            let s = crate::config::load_settings();
            let row = s
                .known_dirs
                .iter()
                .find(|k| k.root.ends_with("archived-proj"))
                .expect("archived row");
            assert!(row.archived);

            let listed = crate::folder::list_known(&s.known_dirs, true);
            assert!(
                listed
                    .active
                    .iter()
                    .any(|k| k.root.ends_with("active-proj"))
            );
            assert!(
                listed
                    .archived
                    .iter()
                    .any(|k| k.root.ends_with("archived-proj"))
            );
            assert!(
                listed
                    .missing
                    .iter()
                    .any(|k| k.root.ends_with("missing-proj"))
            );
            let active_only = crate::folder::list_known(&s.known_dirs, false);
            assert!(active_only.archived.is_empty());
            assert!(active_only.missing.is_empty());
            assert_eq!(cli_args(&["list"]), 0);
            assert_eq!(cli_args(&["list", "--all"]), 0);

            assert_eq!(cli_args(&["unarchive", archived.to_str().unwrap()]), 0);
            let s = crate::config::load_settings();
            let row = s
                .known_dirs
                .iter()
                .find(|k| k.root.ends_with("archived-proj"))
                .expect("unarchived row");
            assert!(!row.archived);
            assert!(archived.is_dir());
        });
    }

    #[test]
    fn one_run_local_writes_lease_and_sets_last_cwd() {
        with_temp_home("run-local", |home| {
            let app = home.join("app");
            std::fs::create_dir_all(&app).unwrap();
            let root = crate::folder::directory_of(&app)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            assert_eq!(cli_args(&["run", app.to_str().unwrap()]), 0);
            let s = crate::config::load_settings();
            assert!(crate::folder::same_root(&s.last_cwd, &root));
            assert!(
                s.known_dirs
                    .iter()
                    .any(|k| crate::folder::same_root(&k.root, &root))
            );
            let lease = crate::control::remote::factories::read_lease(std::path::Path::new(&root))
                .expect("local one run writes a lease marker");
            assert_eq!(lease.pc, crate::control::remote::factories::this_pc(&s));
            assert!(lease.expires_at > crate::util::now_ms());
        });
    }

    #[test]
    fn one_run_other_pc_sets_home_and_pin_and_waits_without_silent_move() {
        with_temp_home("run-remote", |home| {
            let app = home.join("app");
            std::fs::create_dir_all(&app).unwrap();
            let root = crate::folder::directory_of(&app)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            // Set a known last_cwd so we can prove it does not move silently.
            let other = home.join("other");
            std::fs::create_dir_all(&other).unwrap();
            assert_eq!(cli_args(&["open", other.to_str().unwrap()]), 0);
            let before = crate::config::load_settings().last_cwd;
            assert_eq!(cli_args(&["run", app.to_str().unwrap(), "--pc", "PC-B"]), 0);
            let s = crate::config::load_settings();
            assert_eq!(s.last_cwd, before, "offline PC must not move last_cwd here");
            assert_eq!(
                s.factory_home_pc.get(&root).map(String::as_str),
                Some("PC-B")
            );
            assert!(
                s.factory_pins
                    .iter()
                    .any(|p| crate::folder::same_root(p, &root))
            );
            assert!(
                crate::control::remote::factories::read_lease(std::path::Path::new(&root))
                    .is_none(),
                "offline PC must not run a local lease"
            );
        });
    }

    #[test]
    fn one_run_accepts_equals_pc_and_this_pc_is_local() {
        with_temp_home("run-eq", |home| {
            let app = home.join("app");
            std::fs::create_dir_all(&app).unwrap();
            let this = crate::control::remote::factories::this_pc(&crate::config::load_settings());
            let arg = format!("--pc={this}");
            assert_eq!(cli_args(&["run", app.to_str().unwrap(), &arg]), 0);
            let s = crate::config::load_settings();
            let root = crate::folder::directory_of(&app)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            assert!(crate::folder::same_root(&s.last_cwd, &root));
            assert!(
                crate::control::remote::factories::read_lease(std::path::Path::new(&root))
                    .is_some()
            );
        });
    }

    #[test]
    fn one_run_missing_dir_fails_plainly() {
        with_temp_home("run-missing", |home| {
            let missing = home.join("not-there");
            assert_ne!(cli_args(&["run", missing.to_str().unwrap()]), 0);
            assert_ne!(cli_args(&["run"]), 0);
        });
    }

    #[test]
    fn one_help_lists_directory_commands() {
        let help = super::super::help::ONE_HELP.join("\n");
        for verb in [
            "one start",
            "one open",
            "one list",
            "one archive",
            "one unarchive",
            "one run",
        ] {
            assert!(help.contains(verb), "missing help for {verb}");
        }
    }
}
