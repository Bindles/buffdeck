//! FACT-UI: HOME factory strip, `Runs on <PC>` chip and menu, PROJECT header
//! chip (ONE-SPEC §5.1, §5.2, §5.11, D14).
#![allow(dead_code)]

use crate::factory::{self, PcUse};
use crate::folder::{self, KnownDir};
use crate::usage::UsageRow;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcOption {
    pub name: String,
    pub online: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChipAction {
    PickPc(String),
    OpenOn(String),
    Stop,
    TakeOverHere,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChipMenuLine {
    pub text: String,
    pub action: ChipAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeFactoryRow {
    pub root: String,
    pub name: String,
    pub pinned: bool,
    pub archived: bool,
    pub current: bool,
    pub state: String,
    pub home_pc: String,
    pub pc_label: String,
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HomeStrip {
    pub rows: Vec<HomeFactoryRow>,
    pub next_up_count: usize,
    pub more: usize,
    pub line: String,
}

/// Chip text: `this PC`, `Runs on <PC>`, or `Runs on <PC> · offline`.
pub fn chip_label(this_pc: &str, home_pc: &str, online: bool) -> String {
    let this_pc = this_pc.trim();
    let home_pc = home_pc.trim();
    if home_pc.is_empty() || home_pc.eq_ignore_ascii_case(this_pc) {
        "this PC".to_string()
    } else if online {
        format!("Runs on {home_pc}")
    } else {
        format!("Runs on {home_pc} · offline")
    }
}

/// The short chip menu: this PC, each paired PC with its state, then
/// `Open on <PC>`, `Stop`, `Take over here`.
pub fn chip_menu(this_pc: &str, home_pc: &str, pcs: &[PcOption]) -> Vec<ChipMenuLine> {
    let mut out = Vec::new();
    out.push(ChipMenuLine {
        text: "this PC".to_string(),
        action: ChipAction::PickPc(this_pc.to_string()),
    });
    let mut seen: Vec<String> = vec![this_pc.to_ascii_lowercase()];
    for p in pcs {
        let name = p.name.trim();
        if name.is_empty() {
            continue;
        }
        let key = name.to_ascii_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(ChipMenuLine {
            text: format!("{} · {}", name, if p.online { "online" } else { "offline" }),
            action: ChipAction::PickPc(name.to_string()),
        });
    }
    let open_name = if home_pc.trim().is_empty() || home_pc.eq_ignore_ascii_case(this_pc) {
        "this PC".to_string()
    } else {
        home_pc.trim().to_string()
    };
    out.push(ChipMenuLine {
        text: format!("Open on {open_name}"),
        action: ChipAction::OpenOn(home_pc.trim().to_string()),
    });
    out.push(ChipMenuLine {
        text: "Stop".to_string(),
        action: ChipAction::Stop,
    });
    out.push(ChipMenuLine {
        text: "Take over here".to_string(),
        action: ChipAction::TakeOverHere,
    });
    out
}

/// Ticket IDs need not be consecutive. Show them as IDs, never as progress.
pub fn factory_state_line(root: &Path) -> String {
    use crate::board::TicketStage;
    if !root.is_dir() {
        return "Project status unknown".to_owned();
    }
    let board = crate::board::board_from_folder(root);
    if board.tickets.is_empty() {
        return if root.join("docs/tickets").read_dir().is_err() {
            "Ticket status unknown".into()
        } else {
            "No tickets yet".into()
        };
    }
    if let Some(t) = board
        .tickets
        .iter()
        .find(|t| matches!(t.stage, TicketStage::Building | TicketStage::Review))
    {
        let stage = if t.stage == TicketStage::Review {
            "In review"
        } else {
            "Building"
        };
        return format!("{stage} · ticket #{}", t.id);
    }
    if !board.needs_you.is_empty() {
        let n = board.needs_you.len();
        return format!("{n} question{} for you", if n == 1 { "" } else { "s" });
    }
    if board
        .tickets
        .iter()
        .any(|t| t.stage == TicketStage::Tickets && !t.needs_human)
    {
        return "Queued".to_string();
    }
    "Waiting".to_string()
}

/// HOME strip for the search-free view: 4 rows (pinned, then hottest, then
/// recent projects), next-up count and the plain below line.
#[allow(clippy::too_many_arguments)]
pub fn home_strip(
    known: &[KnownDir],
    pins: &[String],
    uses: &[UsageRow],
    peer_uses: &[PcUse],
    overrides: &BTreeMap<String, String>,
    this_pc: &str,
    pcs: &[PcOption],
    now_ms: u64,
    current_root: &str,
) -> HomeStrip {
    let active = folder::home_known(known, "", usize::MAX).0;
    let slots = factory::factory_slots(uses, pins, now_ms);
    let mut roots: Vec<String> = Vec::new();
    for slot in &slots.slots {
        let root = slot.project.root.as_str();
        if Path::new(root).is_dir() && !roots.iter().any(|r| folder::same_root(r, root)) {
            roots.push(root.to_string());
        }
    }
    for kd in &active {
        if roots.len() >= folder::HOME_PROJECTS {
            break;
        }
        if !roots.iter().any(|r| folder::same_root(r, &kd.root)) {
            roots.push(kd.root.clone());
        }
    }
    roots.truncate(folder::HOME_PROJECTS);
    let mut rows = Vec::new();
    let mut known_shown = 0usize;
    for root in &roots {
        let kd = known.iter().find(|k| folder::same_root(&k.root, root));
        let archived = kd.map(|k| k.archived).unwrap_or(false);
        if kd.is_some_and(|k| !k.archived) {
            known_shown += 1;
        }
        let name = folder::directory_of(Path::new(root))
            .map(|d| d.name)
            .unwrap_or_else(|_| root.clone());
        let key = folder::root_key(root);
        let over = overrides
            .iter()
            .find(|(k, _)| folder::root_key(k) == key)
            .map(|(_, v)| v.as_str());
        let home_pc = factory::home_pc_for(root, this_pc, uses, peer_uses, over);
        let online = home_pc.eq_ignore_ascii_case(this_pc)
            || pcs
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&home_pc))
                .map(|p| p.online)
                .unwrap_or(false);
        let pc_label = chip_label(this_pc, &home_pc, online);
        let state = if archived {
            "Archived".to_string()
        } else {
            factory_state_line(Path::new(root))
        };
        rows.push(HomeFactoryRow {
            root: root.clone(),
            name,
            pinned: folder::is_pinned(pins, root),
            archived,
            current: !current_root.trim().is_empty() && folder::same_root(root, current_root),
            state,
            read_only: !home_pc.eq_ignore_ascii_case(this_pc),
            home_pc,
            pc_label,
        });
    }
    let next_up_count = slots
        .next_up
        .iter()
        .filter(|p| {
            Path::new(&p.root).is_dir() && !roots.iter().any(|r| folder::same_root(r, &p.root))
        })
        .count();
    let more = active.len().saturating_sub(known_shown);
    let mut parts: Vec<String> = Vec::new();
    if next_up_count > 0 {
        parts.push(format!("+{} next up", next_up_count));
    }
    if more > 0 {
        parts.push(format!("+{} more", more));
    }
    HomeStrip {
        rows,
        next_up_count,
        more,
        line: parts.join(" · "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::TicketStage;
    use crate::folder::TicketFile;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    const NOW: u64 = 2_000_000_000_000;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-factory-ui-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn root_text(dir: &Path) -> String {
        folder::directory_of(dir)
            .unwrap()
            .root
            .to_string_lossy()
            .to_string()
    }

    fn ticket(id: &str, stage: TicketStage, needs_human: bool) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: format!("Ticket {id}"),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: None,
            run: None,
            attempts: 0,
            needs_human,
        }
    }

    fn use_row(root: &str, tokens: u64) -> UsageRow {
        UsageRow {
            ts: NOW - 1_000,
            dir_root: root.to_string(),
            chat: "c".into(),
            model: "Beam 1.0".into(),
            engine: "freebuff".into(),
            prompt_tokens: tokens,
            tool_calls: 1,
        }
    }

    #[test]
    fn chip_label_reads_this_pc_runs_on_and_offline() {
        assert_eq!(chip_label("PC-A", "PC-A", true), "this PC");
        assert_eq!(chip_label("PC-A", "pc-a", true), "this PC");
        assert_eq!(chip_label("PC-A", "PC-B", true), "Runs on PC-B");
        assert_eq!(chip_label("PC-A", "PC-B", false), "Runs on PC-B · offline");
    }

    #[test]
    fn chip_menu_lists_this_pc_paired_pcs_with_state_then_actions() {
        let pcs = vec![
            PcOption {
                name: "PC-A".into(),
                online: true,
            },
            PcOption {
                name: "PC-B".into(),
                online: true,
            },
            PcOption {
                name: "PC-C".into(),
                online: false,
            },
        ];
        let menu = chip_menu("PC-A", "PC-B", &pcs);
        let texts: Vec<&str> = menu.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            vec![
                "this PC",
                "PC-B · online",
                "PC-C · offline",
                "Open on PC-B",
                "Stop",
                "Take over here"
            ]
        );
        assert_eq!(menu[0].action, ChipAction::PickPc("PC-A".into()));
        assert_eq!(menu[1].action, ChipAction::PickPc("PC-B".into()));
        assert_eq!(menu[3].action, ChipAction::OpenOn("PC-B".into()));
        assert_eq!(menu[4].action, ChipAction::Stop);
        assert_eq!(menu[5].action, ChipAction::TakeOverHere);
        // No paired PC: this PC only, no PC list.
        let only = chip_menu("PC-A", "PC-A", &[]);
        let texts: Vec<&str> = only.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            vec!["this PC", "Open on this PC", "Stop", "Take over here"]
        );
    }

    #[test]
    fn state_line_matches_spec_examples() {
        let base = temp_dir("states");
        let build = base.join("build");
        fs::create_dir_all(build.join("docs/tickets")).unwrap();
        folder::write_ticket(&build, &ticket("001", TicketStage::Done, false)).unwrap();
        folder::write_ticket(&build, &ticket("002", TicketStage::Building, false)).unwrap();
        folder::write_ticket(&build, &ticket("003", TicketStage::Tickets, false)).unwrap();
        assert_eq!(factory_state_line(&build), "Building · ticket #002");

        let needs = base.join("needs");
        fs::create_dir_all(needs.join("docs/tickets")).unwrap();
        folder::write_ticket(&needs, &ticket("001", TicketStage::Spec, true)).unwrap();
        assert_eq!(factory_state_line(&needs), "1 question for you");

        let queued = base.join("queued");
        fs::create_dir_all(queued.join("docs/tickets")).unwrap();
        folder::write_ticket(&queued, &ticket("001", TicketStage::Tickets, false)).unwrap();
        assert_eq!(factory_state_line(&queued), "Queued");

        let empty = base.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(factory_state_line(&empty), "Ticket status unknown");
        fs::create_dir_all(empty.join("docs/tickets")).unwrap();
        assert_eq!(factory_state_line(&empty), "No tickets yet");
        folder::write_ticket(&empty, &ticket("092", TicketStage::Review, false)).unwrap();
        assert_eq!(factory_state_line(&empty), "In review · ticket #092");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn home_strip_shows_pinned_first_hottest_next_then_next_up() {
        let base = temp_dir("strip");
        let mut known = Vec::new();
        let mut roots = Vec::new();
        for i in 0..6u64 {
            let dir = base.join(format!("proj-{i}"));
            fs::create_dir_all(dir.join("docs/tickets")).unwrap();
            folder::write_ticket(&dir, &ticket("001", TicketStage::Tickets, false)).unwrap();
            let root = root_text(&dir);
            folder::touch_known_dir(&mut known, &root, 100 + i, folder::KNOWN_DIRS_CAP);
            roots.push(root);
        }
        // Cold pinned project must be slot 0. Hot projects follow by tokens.
        let pins = vec![roots[0].clone()];
        let uses = vec![
            use_row(&roots[1], 55_000),
            use_row(&roots[2], 54_000),
            use_row(&roots[3], 53_000),
            use_row(&roots[4], 52_000),
            use_row(&roots[5], 51_000),
        ];
        let strip = home_strip(
            &known,
            &pins,
            &uses,
            &[],
            &BTreeMap::new(),
            "PC-A",
            &[],
            NOW,
            &roots[0],
        );
        assert_eq!(strip.rows.len(), 4, "HOME never lists more than 4 projects");
        assert_eq!(strip.rows[0].root, roots[0]);
        assert!(strip.rows[0].pinned);
        assert!(strip.rows[0].current);
        assert_eq!(strip.rows[1].root, roots[1]);
        assert_eq!(strip.rows[2].root, roots[2]);
        assert_eq!(strip.rows[3].root, roots[3]);
        assert_eq!(strip.rows[0].pc_label, "this PC");
        assert!(!strip.rows[0].read_only);
        assert_eq!(
            strip.next_up_count, 2,
            "the two hot projects after the 4 slots"
        );
        assert_eq!(strip.more, 2, "two known projects are not on the strip");
        assert!(strip.line.contains("+2 next up"), "{}", strip.line);
        assert!(strip.line.contains("+2 more"), "{}", strip.line);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn home_strip_marks_another_pc_read_only_and_offline() {
        let base = temp_dir("otherpc");
        let dir = base.join("remote-proj");
        fs::create_dir_all(dir.join("docs/tickets")).unwrap();
        folder::write_ticket(&dir, &ticket("001", TicketStage::Tickets, false)).unwrap();
        let root = root_text(&dir);
        let mut known = Vec::new();
        folder::touch_known_dir(&mut known, &root, 100, folder::KNOWN_DIRS_CAP);
        let mut overrides = BTreeMap::new();
        overrides.insert(root.clone(), "PC-B".into());
        let pcs = vec![PcOption {
            name: "PC-B".into(),
            online: false,
        }];
        let strip = home_strip(
            &known,
            std::slice::from_ref(&root),
            &[],
            &[],
            &overrides,
            "PC-A",
            &pcs,
            NOW,
            "",
        );
        assert_eq!(strip.rows.len(), 1);
        assert_eq!(strip.rows[0].pc_label, "Runs on PC-B · offline");
        assert!(strip.rows[0].read_only);
        assert_eq!(strip.rows[0].state, "Queued");

        // Same factory on its home PC: this PC, not read-only.
        let home = home_strip(
            &known,
            std::slice::from_ref(&root),
            &[],
            &[],
            &overrides,
            "PC-B",
            &pcs,
            NOW,
            "",
        );
        assert_eq!(home.rows[0].pc_label, "this PC");
        assert!(!home.rows[0].read_only);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn project_header_chip_uses_the_same_label_and_pin_rules() {
        // Same chip helper is shared by HOME rows and the PROJECT header.
        let pcs = vec![
            PcOption {
                name: "PC-B".into(),
                online: true,
            },
            PcOption {
                name: "PC-C".into(),
                online: false,
            },
        ];
        assert_eq!(chip_label("PC-A", "PC-A", true), "this PC");
        assert_eq!(chip_label("PC-A", "PC-B", true), "Runs on PC-B");
        assert_eq!(chip_label("PC-A", "PC-C", false), "Runs on PC-C · offline");
        let menu = chip_menu("PC-A", "PC-B", &pcs);
        assert!(menu.iter().any(|m| m.text == "Open on PC-B"));
        assert!(menu.iter().any(|m| m.text == "Take over here"));
    }
}

/// Build rows in reading order. A partial last row keeps the same column width.
pub(super) fn grid_columns(width: f32) -> usize {
    if width >= 980. {
        4
    } else if width >= 600. {
        2
    } else {
        1
    }
}
pub(super) const EMPTY: &str = "No projects yet. Start one below.";
pub(super) fn short_title(name: &str) -> String {
    if name.chars().count() > 22 {
        format!("{}...", name.chars().take(19).collect::<String>())
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod layout_tests {
    use super::{EMPTY, grid_columns, short_title};
    #[test]
    fn home_titles_and_empty_state() {
        assert_eq!(short_title("Field notes"), "Field notes");
        assert_eq!(
            short_title("abcdefghijklmnopqrstuvw"),
            "abcdefghijklmnopqrs..."
        );
        assert_eq!(EMPTY, "No projects yet. Start one below.");
    }
    #[test]
    fn rows_keep_reading_order() {
        assert_eq!(grid_columns(1280.), 4);
        assert_eq!(grid_columns(840.), 2);
        assert_eq!(grid_columns(480.), 1);
    }
}
