//! ONE factories: hot list, 4 slots, slot state, home PC and motion order
//! (ONE-SPEC §5.7, D12; ONE-KANBAN FACT-1).
#![allow(dead_code)]

use crate::folder;
use crate::usage::UsageRow;
use std::path::Path;

/// Hot-list window: 72 hours in milliseconds.
pub const FACTORY_WINDOW_MS: u64 = 72 * 60 * 60 * 1000;
/// Lite threshold: more than 50,000 estimated prompt tokens in the window is hot.
pub const LITE_TOKENS: u64 = 50_000;
/// The app keeps 4 factory slots.
pub const FACTORY_SLOTS: usize = 4;

/// One project on the hot list: hot (above lite in the window) or pinned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotProject {
    pub root: String,
    pub name: String,
    pub prompt_tokens: u64,
    pub last_used: u64,
    pub pinned: bool,
    pub hot: bool,
}

/// Slot state from the project's board and next ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotState {
    Building,
    Queued,
    NeedsYou,
    Waiting,
    Empty,
}

impl SlotState {
    pub fn label(self) -> &'static str {
        match self {
            SlotState::Building => "BUILDING",
            SlotState::Queued => "QUEUED",
            SlotState::NeedsYou => "NEEDS YOU",
            SlotState::Waiting => "WAITING",
            SlotState::Empty => "EMPTY",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactorySlot {
    pub project: HotProject,
    pub state: SlotState,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactorySlots {
    pub slots: Vec<FactorySlot>,
    pub next_up: Vec<HotProject>,
}

/// Token use for one paired PC's view of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PcUse {
    pub pc: String,
    pub prompt_tokens: u64,
    pub last_used: u64,
}

fn project_name(root: &str) -> String {
    Path::new(root)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root.to_string())
}

/// Every hot project plus every pinned project, hottest first (tokens, then
/// last use). Uses rows in the 72 h window and sums them per canonical root.
pub fn hot_projects(uses: &[UsageRow], pins: &[String], now_ms: u64) -> Vec<HotProject> {
    use std::collections::{BTreeMap, BTreeSet};
    let cutoff = now_ms.saturating_sub(FACTORY_WINDOW_MS);
    let mut pin_keys: BTreeSet<String> = BTreeSet::new();
    let mut pins_in_order: Vec<(String, String)> = Vec::new();
    for pin in pins {
        let root = pin.trim();
        if root.is_empty() {
            continue;
        }
        let key = folder::root_key(root);
        if pin_keys.insert(key.clone()) {
            pins_in_order.push((key, root.to_string()));
        }
    }
    struct Acc {
        root: String,
        tokens: u64,
        last_used: u64,
    }
    let mut acc: BTreeMap<String, Acc> = BTreeMap::new();
    for row in uses {
        let root = row.dir_root.trim();
        if root.is_empty() || row.ts < cutoff || row.ts > now_ms {
            continue;
        }
        let key = folder::root_key(root);
        let a = acc.entry(key).or_insert_with(|| Acc {
            root: root.to_string(),
            tokens: 0,
            last_used: 0,
        });
        a.tokens = a.tokens.saturating_add(row.prompt_tokens);
        a.last_used = a.last_used.max(row.ts);
    }
    for (key, root) in &pins_in_order {
        acc.entry(key.clone()).or_insert_with(|| Acc {
            root: root.clone(),
            tokens: 0,
            last_used: 0,
        });
    }
    let mut out: Vec<HotProject> = acc
        .into_iter()
        .map(|(key, a)| HotProject {
            name: project_name(&a.root),
            root: a.root,
            prompt_tokens: a.tokens,
            last_used: a.last_used,
            pinned: pin_keys.contains(&key),
            hot: a.tokens > LITE_TOKENS,
        })
        .collect();
    out.retain(|p| p.hot || p.pinned);
    out.sort_by(|a, b| {
        b.prompt_tokens
            .cmp(&a.prompt_tokens)
            .then_with(|| b.last_used.cmp(&a.last_used))
            .then_with(|| folder::root_key(&a.root).cmp(&folder::root_key(&b.root)))
    });
    out
}

/// Read usage rows from each directory root and build the same hot list.
pub fn hot_projects_from_roots(roots: &[String], pins: &[String], now_ms: u64) -> Vec<HotProject> {
    let mut rows: Vec<UsageRow> = Vec::new();
    for root in roots {
        let root = root.trim();
        if root.is_empty() {
            continue;
        }
        for mut row in crate::usage::read_usage_rows(Path::new(root)) {
            if row.dir_root.trim().is_empty() {
                row.dir_root = root.to_string();
            }
            rows.push(row);
        }
    }
    hot_projects(&rows, pins, now_ms)
}

/// Pinned projects first (in pin order), then the hottest, up to 4 slots.
/// Every other hot project is Next up.
pub fn factory_slots(uses: &[UsageRow], pins: &[String], now_ms: u64) -> FactorySlots {
    use std::collections::BTreeSet;
    let projects = hot_projects(uses, pins, now_ms);
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut slots: Vec<FactorySlot> = Vec::new();
    let mut pin_keys: Vec<String> = Vec::new();
    for pin in pins {
        let root = pin.trim();
        if root.is_empty() {
            continue;
        }
        let key = folder::root_key(root);
        if !pin_keys.contains(&key) {
            pin_keys.push(key);
        }
    }
    for key in &pin_keys {
        if slots.len() >= FACTORY_SLOTS {
            break;
        }
        let Some(project) = projects.iter().find(|p| folder::root_key(&p.root) == *key) else {
            continue;
        };
        used.insert(key.clone());
        slots.push(FactorySlot {
            state: slot_state(Path::new(&project.root)),
            project: project.clone(),
        });
    }
    for project in &projects {
        if slots.len() >= FACTORY_SLOTS {
            break;
        }
        let key = folder::root_key(&project.root);
        if used.insert(key) {
            slots.push(FactorySlot {
                state: slot_state(Path::new(&project.root)),
                project: project.clone(),
            });
        }
    }
    let next_up: Vec<HotProject> = projects
        .into_iter()
        .filter(|p| !used.contains(&folder::root_key(&p.root)))
        .collect();
    FactorySlots { slots, next_up }
}

/// Slot state from the project's board: Building (a ticket is in BUILDING or
/// REVIEW), NeedsYou (the board needs you and nothing is building), Queued
/// (a ready ticket exists), Waiting (no ready ticket), Empty (no tickets or
/// no folder).
pub fn slot_state(root: &Path) -> SlotState {
    use crate::board::TicketStage;
    if !root.is_dir() {
        return SlotState::Empty;
    }
    let board = crate::board::board_from_folder(root);
    if board.tickets.is_empty() {
        return SlotState::Empty;
    }
    let has = |stage: TicketStage| board.tickets.iter().any(|t| t.stage == stage);
    if has(TicketStage::Building) || has(TicketStage::Review) {
        return SlotState::Building;
    }
    if !board.needs_you.is_empty() {
        return SlotState::NeedsYou;
    }
    if board
        .tickets
        .iter()
        .any(|t| t.stage == TicketStage::Tickets && !t.needs_human)
    {
        return SlotState::Queued;
    }
    SlotState::Waiting
}

/// Home PC for one factory: an explicit override wins; else the PC with the
/// most recent token use (local rows vs peer rows); with no token history the
/// project defaults to this PC.
pub fn home_pc_for(
    root: &str,
    this_pc: &str,
    uses: &[UsageRow],
    peer_uses: &[PcUse],
    override_pc: Option<&str>,
) -> String {
    if let Some(pc) = override_pc.map(str::trim).filter(|p| !p.is_empty()) {
        return pc.to_string();
    }
    let key = folder::root_key(root);
    let local_last = uses
        .iter()
        .filter(|r| r.prompt_tokens > 0 && folder::root_key(&r.dir_root) == key)
        .map(|r| r.ts)
        .max()
        .unwrap_or(0);
    let local = this_pc.trim();
    let local = if local.is_empty() { "this PC" } else { local };
    let mut best_pc = local.to_string();
    let mut best_ts = local_last;
    for peer in peer_uses {
        let pc = peer.pc.trim();
        if pc.is_empty() || peer.prompt_tokens == 0 || peer.last_used == 0 {
            continue;
        }
        if peer.last_used > best_ts {
            best_ts = peer.last_used;
            best_pc = pc.to_string();
        }
    }
    best_pc
}

/// Round-robin order over the slot roots: the slot after `last_started` comes
/// first, so no factory starves.
pub fn motion_order(slots: &[HotProject], last_started: Option<&str>) -> Vec<String> {
    let roots: Vec<String> = slots.iter().map(|p| p.root.clone()).collect();
    if roots.is_empty() {
        return roots;
    }
    let start = last_started
        .and_then(|last| roots.iter().position(|r| folder::same_root(r, last)))
        .map(|i| (i + 1) % roots.len())
        .unwrap_or(0);
    let mut out = Vec::with_capacity(roots.len());
    out.extend_from_slice(&roots[start..]);
    out.extend_from_slice(&roots[..start]);
    out
}

pub fn next_up_label(n: usize) -> String {
    format!("+{} next up", n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::TicketStage;
    use crate::folder::{self, TicketFile};
    use crate::usage::{self, UsageRow};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    const NOW: u64 = 2_000_000_000_000;
    const HOUR: u64 = 60 * 60 * 1000;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-factory-{}-{}-{}",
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

    fn row(root: &str, chat: &str, tokens: u64, ts: u64) -> UsageRow {
        UsageRow {
            ts,
            dir_root: root.to_string(),
            chat: chat.to_string(),
            model: "Beam 1.0".into(),
            engine: "freebuff".into(),
            prompt_tokens: tokens,
            tool_calls: 1,
        }
    }

    fn ticket(id: &str, stage: TicketStage, needs_human: bool) -> TicketFile {
        TicketFile {
            id: id.to_string(),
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

    #[test]
    fn window_keeps_72h_and_drops_older() {
        let base = temp_dir("window");
        let app = base.join("app");
        let other = base.join("other");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&other).unwrap();
        let a = root_text(&app);
        let o = root_text(&other);
        let uses = vec![
            row(&a, "c1", 30_000, NOW - 2 * HOUR),
            row(&a, "c2", 25_000, NOW - 10 * HOUR),
            row(&a, "old", 90_000, NOW - FACTORY_WINDOW_MS - 1),
            row(&o, "c3", 49_000, NOW - HOUR),
        ];
        let hot = hot_projects(&uses, &[], NOW);
        let names: Vec<&str> = hot.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["app"]);
        assert_eq!(hot[0].prompt_tokens, 55_000);
        assert!(!hot[0].pinned);
        assert!(hot[0].hot);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn exactly_lite_is_cold() {
        let uses = vec![row("C:/work/app", "c1", LITE_TOKENS, NOW)];
        assert!(hot_projects(&uses, &[], NOW).is_empty());
    }

    #[test]
    fn above_lite_is_hot() {
        let uses = vec![row("C:/work/app", "c1", LITE_TOKENS + 1, NOW)];
        let hot = hot_projects(&uses, &[], NOW);
        assert_eq!(hot.len(), 1);
        assert_eq!(hot[0].prompt_tokens, LITE_TOKENS + 1);
        assert!(hot[0].hot);
    }

    #[test]
    fn multiple_chats_in_window_sum_for_one_project() {
        let uses = vec![
            row("C:/work/app", "c1", 20_000, NOW - 20 * HOUR),
            row("C:/work/app", "c2", 20_000, NOW - 10 * HOUR),
            row("C:/work/app", "c3", 20_000, NOW - HOUR),
        ];
        let hot = hot_projects(&uses, &[], NOW);
        assert_eq!(hot.len(), 1);
        assert_eq!(hot[0].prompt_tokens, 60_000);
    }

    #[test]
    fn pins_are_added_even_when_cold() {
        let uses = vec![row("C:/work/app", "c1", LITE_TOKENS, NOW)];
        let hot = hot_projects(&uses, &["C:/work/cold".into()], NOW);
        assert_eq!(hot.len(), 1);
        assert_eq!(hot[0].root, "C:/work/cold");
        assert!(hot[0].pinned);
        assert!(!hot[0].hot);
        assert_eq!(hot[0].prompt_tokens, 0);
    }

    #[test]
    fn pinned_hot_project_is_marked_and_not_duplicated() {
        let uses = vec![row("C:/work/app", "c1", 80_000, NOW)];
        let hot = hot_projects(&uses, &["C:/work/app/".into()], NOW);
        assert_eq!(hot.len(), 1);
        assert!(hot[0].pinned);
        assert!(hot[0].hot);
        assert_eq!(hot[0].prompt_tokens, 80_000);
    }

    #[test]
    fn hot_projects_sort_by_tokens_then_recent_use() {
        let uses = vec![
            row("C:/work/a", "c1", 60_000, NOW - 3 * HOUR),
            row("C:/work/b", "c1", 90_000, NOW - 5 * HOUR),
            row("C:/work/c", "c1", 60_000, NOW - HOUR),
        ];
        let hot = hot_projects(&uses, &[], NOW);
        let names: Vec<&str> = hot.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["b", "c", "a"]);
        assert_eq!(hot[0].prompt_tokens, 90_000);
        assert_eq!(hot[1].prompt_tokens, 60_000);
        assert_eq!(hot[2].prompt_tokens, 60_000);
    }

    #[test]
    fn pin_cap_refuses_fifth_pin() {
        let mut pins: Vec<String> = Vec::new();
        for name in ["a", "b", "c", "d"] {
            assert_eq!(
                folder::toggle_pin(&mut pins, &format!("C:/work/{name}")),
                Ok(true)
            );
        }
        let err = folder::toggle_pin(&mut pins, "C:/work/e").unwrap_err();
        assert!(err.contains("4 factories max"), "{err}");
        assert_eq!(pins.len(), folder::FACTORY_PINS_MAX);
        assert_eq!(folder::toggle_pin(&mut pins, "C:/work/b"), Ok(false));
        assert_eq!(pins.len(), 3);
    }

    #[test]
    fn slots_put_pinned_first_in_pin_order_then_hottest() {
        let uses = vec![
            row("C:/work/hot1", "c1", 90_000, NOW),
            row("C:/work/hot2", "c1", 80_000, NOW),
            row("C:/work/hot3", "c1", 70_000, NOW),
            row("C:/work/hot4", "c1", 60_000, NOW),
        ];
        let pins = vec!["C:/work/cold".to_string(), "C:/work/hot3".to_string()];
        let out = factory_slots(&uses, &pins, NOW);
        let names: Vec<&str> = out.slots.iter().map(|s| s.project.name.as_str()).collect();
        assert_eq!(names, vec!["cold", "hot3", "hot1", "hot2"]);
        assert_eq!(out.next_up.len(), 1);
        assert_eq!(out.next_up[0].name, "hot4");
    }

    #[test]
    fn slots_cap_at_four_and_rest_is_next_up() {
        let uses: Vec<UsageRow> = (0..6)
            .map(|i| {
                row(
                    &format!("C:/work/p{i}"),
                    "c1",
                    100_000 - i as u64 * 1_000,
                    NOW,
                )
            })
            .collect();
        let out = factory_slots(&uses, &[], NOW);
        assert_eq!(out.slots.len(), FACTORY_SLOTS);
        assert_eq!(out.next_up.len(), 2);
        assert_eq!(out.next_up[0].name, "p4");
        assert_eq!(out.next_up[1].name, "p5");
        assert_eq!(next_up_label(out.next_up.len()), "+2 next up");
    }

    #[test]
    fn slots_do_not_duplicate_pinned_hot_project() {
        let uses = vec![row("C:/work/app", "c1", 90_000, NOW)];
        let pins = vec!["C:/work/app".to_string(), "C:/work/app/".to_string()];
        let out = factory_slots(&uses, &pins, NOW);
        assert_eq!(out.slots.len(), 1);
        assert_eq!(out.slots[0].project.name, "app");
        assert!(out.next_up.is_empty());
    }

    #[test]
    fn slot_state_building_or_review() {
        let base = temp_dir("building");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        folder::write_ticket(&app, &ticket("001", TicketStage::Building, false)).unwrap();
        assert_eq!(slot_state(&app), SlotState::Building);
        let base2 = temp_dir("review");
        let app2 = base2.join("app");
        fs::create_dir_all(&app2).unwrap();
        folder::write_ticket(&app2, &ticket("001", TicketStage::Review, false)).unwrap();
        assert_eq!(slot_state(&app2), SlotState::Building);
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&base2);
    }

    #[test]
    fn slot_state_queued_when_ready_ticket_exists() {
        let base = temp_dir("queued");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        folder::write_ticket(&app, &ticket("001", TicketStage::Tickets, false)).unwrap();
        assert_eq!(slot_state(&app), SlotState::Queued);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn slot_state_needs_you_when_nothing_is_building() {
        let base = temp_dir("needs");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        folder::write_ticket(&app, &ticket("001", TicketStage::Spec, true)).unwrap();
        folder::write_ticket(&app, &ticket("002", TicketStage::Tickets, false)).unwrap();
        assert_eq!(slot_state(&app), SlotState::NeedsYou);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn slot_state_building_wins_over_needs_you() {
        let base = temp_dir("building-wins");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        folder::write_ticket(&app, &ticket("001", TicketStage::Building, false)).unwrap();
        folder::write_ticket(&app, &ticket("002", TicketStage::Spec, true)).unwrap();
        assert_eq!(slot_state(&app), SlotState::Building);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn slot_state_waiting_and_empty() {
        let base = temp_dir("waiting");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        assert_eq!(slot_state(&app), SlotState::Empty);
        folder::write_ticket(&app, &ticket("001", TicketStage::Grilling, false)).unwrap();
        assert_eq!(slot_state(&app), SlotState::Waiting);
        folder::write_ticket(&app, &ticket("002", TicketStage::Done, false)).unwrap();
        assert_eq!(slot_state(&app), SlotState::Waiting);
        assert_eq!(slot_state(&base.join("missing")), SlotState::Empty);
        assert_eq!(SlotState::NeedsYou.label(), "NEEDS YOU");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn home_pc_picks_most_recent_token_use() {
        let uses = vec![
            row("C:/work/app", "c1", 90_000, NOW - 5 * HOUR),
            row("C:/work/other", "c1", 10_000, NOW),
        ];
        let peers = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 100,
            last_used: NOW - HOUR,
        }];
        assert_eq!(
            home_pc_for("C:/work/app", "PC-A", &uses, &peers, None),
            "PC-B"
        );
        assert_eq!(home_pc_for("C:/work/app", "PC-A", &uses, &[], None), "PC-A");
    }

    #[test]
    fn home_pc_defaults_this_pc_with_no_history_and_honours_override() {
        assert_eq!(home_pc_for("C:/work/cold", "PC-A", &[], &[], None), "PC-A");
        let one_peer = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 10,
            last_used: NOW,
        }];
        assert_eq!(
            home_pc_for("C:/work/cold", "PC-A", &[], &one_peer, None),
            "PC-B"
        );
        let peers = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 10,
            last_used: NOW,
        }];
        assert_eq!(
            home_pc_for("C:/work/cold", "PC-A", &[], &peers, Some("PC-C")),
            "PC-C"
        );
        assert_eq!(
            home_pc_for("C:/work/cold", "PC-A", &[], &[], Some("  ")),
            "PC-A"
        );
    }

    #[test]
    fn home_pc_tie_prefers_local_pc() {
        let uses = vec![row("C:/work/app", "c1", 70_000, NOW)];
        let peers = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 70_000,
            last_used: NOW,
        }];
        assert_eq!(
            home_pc_for("C:/work/app", "PC-A", &uses, &peers, None),
            "PC-A"
        );
    }

    #[test]
    fn motion_order_rotates_after_last_started() {
        let projects: Vec<HotProject> = ["a", "b", "c"]
            .iter()
            .map(|name| HotProject {
                root: format!("C:/work/{name}"),
                name: (*name).to_string(),
                prompt_tokens: 60_000,
                last_used: NOW,
                pinned: false,
                hot: true,
            })
            .collect();
        let order = motion_order(&projects, Some("C:/work/a"));
        assert_eq!(
            order,
            vec![
                "C:/work/b".to_string(),
                "C:/work/c".to_string(),
                "C:/work/a".to_string()
            ]
        );
        let order = motion_order(&projects, Some("C:/work/c"));
        assert_eq!(order[0], "C:/work/a");
        let order = motion_order(&projects, None);
        assert_eq!(order[0], "C:/work/a");
        let order = motion_order(&projects, Some("C:/work/gone"));
        assert_eq!(order[0], "C:/work/a");
    }

    #[test]
    fn hot_list_reads_usage_rows_from_roots() {
        let base = temp_dir("from-roots");
        let app = base.join("app");
        let cold = base.join("cold");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(&cold).unwrap();
        let ar = root_text(&app);
        let cr = root_text(&cold);
        let path = usage::usage_path(&app);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let jsonl = format!(
            "{}\n{}\n",
            serde_json::to_string(&row(&ar, "c1", 30_000, NOW - HOUR)).unwrap(),
            serde_json::to_string(&row(&ar, "c2", 25_000, NOW - 2 * HOUR)).unwrap()
        );
        fs::write(&path, jsonl).unwrap();
        let hot =
            hot_projects_from_roots(&[ar.clone(), cr.clone()], std::slice::from_ref(&cr), NOW);
        let names: Vec<&str> = hot.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["app", "cold"]);
        assert!(hot[0].hot);
        assert!(!hot[1].hot);
        assert!(hot[1].pinned);
        let _ = fs::remove_dir_all(&base);
    }
}
