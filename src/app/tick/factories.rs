//! FACT-WIRE: app tick scheduling for factories in motion (ONE-SPEC §5.7, D1, D13, D14).
//!
//! Starts at most 4 runs, one per factory, round-robin over runnable slots and
//! Next-up projects, only on the factory's home PC, only while present or
//! Takeover when I'm away is ON. A signed per-factory lease marker (30 s TTL)
//! is renewed each tick and released when the run ends.

use crate::app::AppView;
use crate::factory::{self, PcUse};
use crate::usage::UsageRow;
use std::collections::BTreeMap;
use std::path::Path;

pub const MAX_FACTORY_RUNS: usize = 4;

#[derive(Clone, Debug, Default)]
pub struct FactoryTickState {
    pub last_present_ms: i64,
    pub running: Vec<FactoryRun>,
    pub last_started: Option<String>,
    pub leased: Vec<String>,
    pub uses: Vec<UsageRow>,
    pub uses_roots: Vec<String>,
    pub uses_ms: i64,
    pub checked_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactoryRun {
    pub root: String,
    pub pc: String,
    pub ticket: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FactoryPlan {
    pub runs: Vec<FactoryRun>,
    pub started: Vec<FactoryRun>,
}

pub struct FactoryTick<'a> {
    pub uses: &'a [UsageRow],
    pub peer_uses: &'a [PcUse],
    pub pins: &'a [String],
    pub overrides: &'a BTreeMap<String, String>,
    pub this_pc: &'a str,
    pub last_started: Option<&'a str>,
    pub running: &'a [FactoryRun],
    pub lease_owner: &'a dyn Fn(&str) -> Option<String>,
    pub motion_on: bool,
    pub present: bool,
    pub takeover_when_away: bool,
    pub now_ms: u64,
}

fn ready_ticket(root: &Path) -> Option<String> {
    let board = crate::board::board_from_folder(root);
    board
        .tickets
        .iter()
        .find(|t| t.stage == crate::board::TicketStage::Tickets && !t.needs_human)
        .map(|t| t.id.clone())
}

fn building_ticket(root: &Path) -> Option<String> {
    let board = crate::board::board_from_folder(root);
    board
        .tickets
        .iter()
        .find(|t| {
            t.stage == crate::board::TicketStage::Building
                || t.stage == crate::board::TicketStage::Review
        })
        .map(|t| t.id.clone())
}

fn same_root(a: &str, b: &str) -> bool {
    crate::folder::same_root(a, b)
}

/// Pure tick plan: active runs plus new local starts. At most 4 runs, one per
/// factory, round-robin after `last_started`, only on the home PC, only while
/// present or takeover is ON, and never when a live lease belongs to another PC.
pub fn plan_factories(t: &FactoryTick<'_>) -> FactoryPlan {
    let mut plan = FactoryPlan::default();
    if !t.motion_on {
        return plan;
    }
    let slots = factory::factory_slots(t.uses, t.pins, t.now_ms);
    let mut projects: Vec<factory::HotProject> =
        slots.slots.iter().map(|s| s.project.clone()).collect();
    projects.extend(slots.next_up.iter().cloned());
    for r in t.running {
        if !projects.iter().any(|p| same_root(&p.root, &r.root)) && Path::new(&r.root).is_dir() {
            projects.push(factory::HotProject {
                root: r.root.clone(),
                name: r.root.clone(),
                prompt_tokens: 0,
                last_used: 0,
                pinned: false,
                hot: false,
            });
        }
    }
    let home_of = |root: &str| -> String {
        // A live lease held by this PC means this PC is the home PC (a peer
        // claimed it for a one-click move before its local settings changed).
        if let Some(owner) = (t.lease_owner)(root)
            && owner.eq_ignore_ascii_case(t.this_pc)
        {
            return t.this_pc.to_string();
        }
        let key = crate::folder::root_key(root);
        let over = t
            .overrides
            .iter()
            .find(|(k, _)| crate::folder::root_key(k) == key)
            .map(|(_, v)| v.as_str());
        factory::home_pc_for(root, t.this_pc, t.uses, t.peer_uses, over)
    };
    let blocked_by_other = |root: &str| -> bool {
        (t.lease_owner)(root)
            .map(|pc| !pc.eq_ignore_ascii_case(t.this_pc))
            .unwrap_or(false)
    };

    // Existing live runs: a ticket in BUILDING/REVIEW, or a factory started by
    // an earlier tick that is still on the same ready ticket. One run per
    // factory. When the ticket changed (the old one finished), the start loop
    // below starts the next ready ticket in the same tick cycle.
    for p in &projects {
        let path = Path::new(&p.root);
        let state = factory::slot_state(path);
        if blocked_by_other(&p.root) {
            continue;
        }
        let previous = t.running.iter().find(|r| same_root(&r.root, &p.root));
        let (active, ticket) = match state {
            factory::SlotState::Building => (true, building_ticket(path)),
            factory::SlotState::Queued => match (previous, ready_ticket(path)) {
                (Some(prev), Some(ready)) if prev.ticket.as_deref() == Some(ready.as_str()) => {
                    (true, Some(ready))
                }
                _ => (false, None),
            },
            _ => (false, None),
        };
        if active && plan.runs.len() < MAX_FACTORY_RUNS {
            plan.runs.push(FactoryRun {
                root: p.root.clone(),
                pc: home_of(&p.root),
                ticket,
            });
        }
    }

    let may_start = t.present || t.takeover_when_away;
    if may_start {
        let slot_projects: Vec<factory::HotProject> =
            slots.slots.iter().map(|s| s.project.clone()).collect();
        let mut order = factory::motion_order(&slot_projects, t.last_started);
        for p in &slots.next_up {
            if !order.iter().any(|r| same_root(r, &p.root)) {
                order.push(p.root.clone());
            }
        }
        for r in t.running {
            if !order.iter().any(|x| same_root(x, &r.root)) && Path::new(&r.root).is_dir() {
                order.push(r.root.clone());
            }
        }
        for root in order {
            if plan.runs.len() >= MAX_FACTORY_RUNS {
                break;
            }
            if plan.runs.iter().any(|r| same_root(&r.root, &root)) {
                continue;
            }
            if blocked_by_other(&root) {
                continue;
            }
            let path = Path::new(&root);
            if factory::slot_state(path) != factory::SlotState::Queued {
                continue;
            }
            let home = home_of(&root);
            if !home.eq_ignore_ascii_case(t.this_pc) {
                continue;
            }
            let Some(ticket) = ready_ticket(path) else {
                continue;
            };
            let run = FactoryRun {
                root: root.clone(),
                pc: home,
                ticket: Some(ticket),
            };
            plan.started.push(run.clone());
            plan.runs.push(run);
        }
    }
    plan
}

/// Claim or renew the lease marker for this PC. A live lease of another PC is
/// refused and left untouched, so two PCs never run one factory at once.
pub fn ensure_lease(root: &Path, pc: &str, now_ms: i64) -> Result<bool, String> {
    if let Some(l) = crate::control::remote::factories::read_lease(root)
        && l.expires_at > now_ms
        && !l.pc.eq_ignore_ascii_case(pc.trim())
    {
        return Err(format!("{} holds the live factory lease", l.pc));
    }
    crate::control::remote::factories::write_lease(
        root,
        pc,
        now_ms,
        crate::control::remote::factories::LEASE_TTL_MS,
    )?;
    Ok(true)
}

/// Release the lease marker only when it belongs to this PC.
pub fn release_if_ours(root: &Path, pc: &str) -> bool {
    let ours = crate::control::remote::factories::read_lease(root)
        .map(|l| l.pc.eq_ignore_ascii_case(pc.trim()))
        .unwrap_or(false);
    ours && crate::control::remote::factories::release_lease(root)
}

/// Coarse peer use from fleet snapshots: account `today_tokens` + `project`.
/// Desktop rows add zero tokens and never make a project hot on their own.
pub fn peer_uses_from_snapshots(
    peers: &[(String, Option<crate::fleet::MachineSnapshot>)],
) -> Vec<PcUse> {
    let mut out: BTreeMap<(String, String), PcUse> = BTreeMap::new();
    for (fallback, snap) in peers {
        let Some(s) = snap else { continue };
        let pc = if s.machine_name.trim().is_empty() {
            fallback.trim()
        } else {
            s.machine_name.trim()
        };
        if pc.is_empty() {
            continue;
        }
        for a in &s.accounts {
            let Some(root) = a
                .project
                .as_deref()
                .map(str::trim)
                .filter(|r| !r.is_empty())
            else {
                continue;
            };
            if a.today_tokens == 0 {
                continue;
            }
            let key = (pc.to_ascii_lowercase(), crate::folder::root_key(root));
            let e = out.entry(key).or_insert_with(|| PcUse {
                pc: pc.to_string(),
                prompt_tokens: 0,
                last_used: 0,
            });
            e.prompt_tokens = e.prompt_tokens.saturating_add(a.today_tokens);
            e.last_used = e.last_used.max(s.updated_at.max(0) as u64);
        }
    }
    out.into_values().collect()
}

impl AppView {
    /// FACT-WIRE tick: presence/takeover gate, hot-list refresh, factory plans,
    /// lease renew/release and signed peer factory commands.
    pub(super) fn tick_one_factories(&mut self, now: i64, mut dirty: bool) -> bool {
        use crate::control::remote::factories as rf;

        // User presence: focused window and not in manual brain-away mode.
        let active_now = self.window_active && !self.brain_away;
        if self.factory_tick.last_present_ms == 0 || active_now {
            self.factory_tick.last_present_ms = now;
        }
        let away_ms = self.settings.away_after_mins.clamp(
            crate::config::MIN_AWAY_AFTER_MINS,
            crate::config::MAX_AWAY_AFTER_MINS,
        ) as i64
            * 60_000;
        let away = !active_now
            && self.factory_tick.last_present_ms > 0
            && now.saturating_sub(self.factory_tick.last_present_ms) >= away_ms;
        let present = !away;
        let local_pc = rf::this_pc(&self.settings);

        // Signed peer factory commands queued by `/factory-action`.
        for cmd in self.control.take_factory_commands() {
            match cmd.action.as_str() {
                "open" => {
                    if let Ok(dir) = crate::folder::directory_of(Path::new(&cmd.root)) {
                        let root = dir.root.to_string_lossy().to_string();
                        self.settings.one_ui = true;
                        self.one.screen = crate::views_one::OneScreen::Board;
                        self.settings.last_cwd = crate::config::clean_cwd(&root);
                        crate::folder::touch_known_dir(
                            &mut self.settings.known_dirs,
                            &root,
                            crate::folder::known_now(),
                            crate::folder::KNOWN_DIRS_CAP,
                        );
                        self.save_settings();
                        dirty = true;
                    }
                }
                "stop" => {
                    if release_if_ours(Path::new(&cmd.root), &local_pc) {
                        dirty = true;
                    }
                    self.factory_tick
                        .running
                        .retain(|r| !same_root(&r.root, &cmd.root));
                    self.factory_tick
                        .leased
                        .retain(|r| !same_root(r, &cmd.root));
                }
                "run" => {
                    if !self
                        .factory_tick
                        .running
                        .iter()
                        .any(|r| same_root(&r.root, &cmd.root))
                    {
                        self.factory_tick.running.push(FactoryRun {
                            root: cmd.root.clone(),
                            pc: local_pc.clone(),
                            ticket: None,
                        });
                    }
                    dirty = true;
                }
                _ => {}
            }
        }

        // Hot-list inputs refresh every 30 s or when the project set changes.
        let now_u = now.max(0) as u64;
        let pins = self.settings.factory_pins.clone();
        let mut roots: Vec<String> = Vec::new();
        for k in &self.settings.known_dirs {
            if !k.archived
                && Path::new(&k.root).is_dir()
                && !roots.iter().any(|r| same_root(r, &k.root))
            {
                roots.push(k.root.clone());
            }
        }
        for p in &pins {
            if Path::new(p).is_dir() && !roots.iter().any(|r| same_root(r, p)) {
                roots.push(p.clone());
            }
        }
        let roots_changed = roots.len() != self.factory_tick.uses_roots.len()
            || roots
                .iter()
                .zip(&self.factory_tick.uses_roots)
                .any(|(a, b)| !same_root(a, b));
        if roots_changed
            || self.factory_tick.uses_ms == 0
            || now - self.factory_tick.uses_ms >= 30_000
        {
            let mut rows = Vec::new();
            for root in &roots {
                for mut row in crate::usage::read_usage_rows(Path::new(root)) {
                    if row.dir_root.trim().is_empty() {
                        row.dir_root = root.clone();
                    }
                    rows.push(row);
                }
            }
            self.factory_tick.uses = rows;
            self.factory_tick.uses_roots = roots;
            self.factory_tick.uses_ms = now;
        }
        if self.factory_tick.checked_ms != 0
            && now.saturating_sub(self.factory_tick.checked_ms) < 1000
        {
            return dirty;
        }
        self.factory_tick.checked_ms = now;

        let peer_input: Vec<(String, Option<crate::fleet::MachineSnapshot>)> = self
            .peer_states
            .iter()
            .map(|p| {
                let name = p
                    .snapshot
                    .as_ref()
                    .map(|s| s.machine_name.clone())
                    .unwrap_or_else(|| p.addr.clone());
                (name, p.snapshot.clone())
            })
            .collect();
        let peer_uses = peer_uses_from_snapshots(&peer_input);
        let overrides = self.settings.factory_home_pc.clone();
        let uses = self.factory_tick.uses.clone();
        let running = self.factory_tick.running.clone();
        let last_started = self.factory_tick.last_started.clone();
        let lease_owner = |root: &str| -> Option<String> {
            let dir = crate::folder::directory_of(Path::new(root)).ok()?;
            let l = rf::read_lease(&dir.root)?;
            (l.expires_at > now).then_some(l.pc)
        };
        let plan = plan_factories(&FactoryTick {
            uses: &uses,
            peer_uses: &peer_uses,
            pins: &pins,
            overrides: &overrides,
            this_pc: &local_pc,
            last_started: last_started.as_deref(),
            running: &running,
            lease_owner: &lease_owner,
            motion_on: self.settings.factories_in_motion,
            present,
            takeover_when_away: self.settings.takeover_when_away,
            now_ms: now_u,
        });

        let mut local_now: Vec<FactoryRun> = Vec::new();
        for run in &plan.runs {
            if !run.pc.eq_ignore_ascii_case(&local_pc) {
                continue;
            }
            match ensure_lease(Path::new(&run.root), &local_pc, now) {
                Ok(_) => local_now.push(run.clone()),
                Err(e) => {
                    crate::log::bd_log!(info, "factories", "lease blocked for {}: {}", run.root, e);
                }
            }
        }
        let mut started_now = 0usize;
        for run in &plan.started {
            if run.pc.eq_ignore_ascii_case(&local_pc)
                && local_now.iter().any(|r| same_root(&r.root, &run.root))
            {
                started_now += 1;
                crate::log::bd_log!(
                    info,
                    "factories",
                    "run {} ticket {} on {}",
                    run.root,
                    run.ticket.as_deref().unwrap_or("-"),
                    run.pc
                );
            }
        }
        if started_now > 0 {
            let last = plan.started.iter().rev().find(|r| {
                r.pc.eq_ignore_ascii_case(&local_pc)
                    && local_now.iter().any(|x| same_root(&x.root, &r.root))
            });
            if let Some(r) = last {
                self.factory_tick.last_started = Some(r.root.clone());
            }
            dirty = true;
        }
        for old in &self.factory_tick.leased {
            if !local_now.iter().any(|r| same_root(&r.root, old)) {
                release_if_ours(Path::new(old), &local_pc);
            }
        }
        let before_leased = self.factory_tick.leased.clone();
        self.factory_tick.leased = local_now.iter().map(|r| r.root.clone()).collect();
        self.factory_tick.running = local_now;
        let before_roots: Vec<String> = before_leased.clone();
        if before_roots.len() != self.factory_tick.leased.len()
            || before_roots
                .iter()
                .zip(&self.factory_tick.leased)
                .any(|(a, b)| !same_root(a, b))
        {
            dirty = true;
        }
        dirty
    }
}

#[cfg(test)]
trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
#[cfg(test)]
impl<T> Pipe for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::TicketStage;
    use crate::config::Settings;
    use crate::folder::{self, TicketFile};
    use crate::usage::UsageRow;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    const NOW: u64 = 2_000_000_000_000;
    const HOUR: u64 = 60 * 60 * 1000;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-factory-wire-{}-{}-{}",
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

    fn queued_project(tag: &str) -> (PathBuf, String) {
        let base = temp_dir(tag);
        fs::create_dir_all(base.join("docs/tickets")).unwrap();
        folder::write_ticket(&base, &ticket("001", TicketStage::Done, false)).unwrap();
        folder::write_ticket(&base, &ticket("002", TicketStage::Tickets, false)).unwrap();
        let root = root_text(&base);
        (base, root)
    }

    fn running_of(plan: &FactoryPlan) -> Vec<FactoryRun> {
        plan.started.clone()
    }

    fn building_project(tag: &str) -> (PathBuf, String) {
        let base = temp_dir(tag);
        fs::create_dir_all(base.join("docs/tickets")).unwrap();
        folder::write_ticket(&base, &ticket("001", TicketStage::Building, false)).unwrap();
        let root = root_text(&base);
        (base, root)
    }

    fn use_row(root: &str, tokens: u64) -> UsageRow {
        UsageRow {
            ts: NOW - HOUR,
            dir_root: root.to_string(),
            chat: "c".into(),
            model: "Beam 1.0".into(),
            engine: "freebuff".into(),
            prompt_tokens: tokens,
            tool_calls: 1,
        }
    }

    fn plan_for<'a>(
        uses: &'a [UsageRow],
        pins: &'a [String],
        overrides: &'a BTreeMap<String, String>,
        last_started: Option<&'a str>,
        running: &'a [FactoryRun],
        owner: &'a dyn Fn(&str) -> Option<String>,
    ) -> FactoryPlan {
        let peers: Vec<PcUse> = Vec::new();
        plan_factories(&FactoryTick {
            uses,
            peer_uses: &peers,
            pins,
            overrides,
            this_pc: "PC-A",
            last_started,
            running,
            lease_owner: owner,
            motion_on: true,
            present: true,
            takeover_when_away: false,
            now_ms: NOW,
        })
    }

    #[test]
    fn motion_off_starts_nothing_and_holds_no_leases() {
        let (_a, a) = queued_project("off");
        let uses = vec![use_row(&a, 80_000)];
        let overrides = BTreeMap::new();
        let owner = |_r: &str| None;
        let peers: Vec<PcUse> = Vec::new();
        let out = plan_factories(&FactoryTick {
            uses: &uses,
            peer_uses: &peers,
            pins: &[],
            overrides: &overrides,
            this_pc: "PC-A",
            last_started: None,
            running: &[],
            lease_owner: &owner,
            motion_on: false,
            present: true,
            takeover_when_away: true,
            now_ms: NOW,
        });
        assert!(out.started.is_empty());
        assert!(out.runs.is_empty());
        let _ = fs::remove_dir_all(_a);
    }

    #[test]
    fn motion_starts_one_ready_ticket_then_next_ticket_in_same_tick_cycle() {
        let (base, root) = queued_project("next");
        let uses = vec![use_row(&root, 80_000)];
        let overrides = BTreeMap::new();
        let owner = |_r: &str| None;
        let out = plan_for(&uses, &[], &overrides, None, &[], &owner);
        assert_eq!(out.started.len(), 1);
        assert_eq!(out.started[0].root, root);
        assert_eq!(out.started[0].ticket.as_deref(), Some("002"));
        assert_eq!(out.runs.len(), 1);
        // Finish 002 and make 003 ready: the same factory starts 003 in the
        // next tick cycle (one live run per factory, never two).
        folder::write_ticket(&base, &ticket("002", TicketStage::Done, false)).unwrap();
        folder::write_ticket(&base, &ticket("003", TicketStage::Tickets, false)).unwrap();
        let running = vec![FactoryRun {
            root: root.clone(),
            pc: "PC-A".into(),
            ticket: Some("002".into()),
        }];
        let out = plan_for(&uses, &[], &overrides, Some(&root), &running, &owner);
        assert_eq!(out.started.len(), 1);
        assert_eq!(out.started[0].ticket.as_deref(), Some("003"));
        assert_eq!(out.runs.len(), 1);
        // Same ready ticket on the next tick: renew the run, do not start twice.
        let same = vec![FactoryRun {
            root: root.clone(),
            pc: "PC-A".into(),
            ticket: Some("003".into()),
        }];
        let out = plan_for(&uses, &[], &overrides, Some(&root), &same, &owner);
        assert!(out.started.is_empty());
        assert_eq!(out.runs.len(), 1);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn no_new_runs_when_away_without_takeover_and_runs_with_takeover_on() {
        let (base, root) = queued_project("away");
        let uses = vec![use_row(&root, 80_000)];
        let overrides = BTreeMap::new();
        let owner = |_r: &str| None;
        let peers: Vec<PcUse> = Vec::new();
        let away = |takeover| {
            plan_factories(&FactoryTick {
                uses: &uses,
                peer_uses: &peers,
                pins: &[],
                overrides: &overrides,
                this_pc: "PC-A",
                last_started: None,
                running: &[],
                lease_owner: &owner,
                motion_on: true,
                present: false,
                takeover_when_away: takeover,
                now_ms: NOW,
            })
        };
        assert!(away(false).started.is_empty());
        assert_eq!(away(true).started.len(), 1);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn only_the_home_pc_starts_a_factory() {
        let (base, root) = queued_project("home");
        let uses = vec![use_row(&root, 80_000)];
        let mut overrides = BTreeMap::new();
        overrides.insert(root.clone(), "PC-B".into());
        let owner = |_r: &str| None;
        let out = plan_for(&uses, &[], &overrides, None, &[], &owner);
        assert!(out.started.is_empty(), "PC-A cannot start PC-B's factory");
        assert!(out.runs.is_empty(), "PC-A holds no run for PC-B's factory");
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn never_two_pcs_on_one_factory_live_lease_blocks_the_other_pc() {
        let (base, root) = queued_project("lease");
        let uses = vec![use_row(&root, 80_000)];
        let overrides = BTreeMap::new();
        let owner = |_r: &str| Some("PC-B".to_string());
        let out = plan_for(&uses, &[], &overrides, None, &[], &owner);
        assert!(out.started.is_empty());
        assert!(out.runs.is_empty());
        let stale = |_r: &str| None;
        let out = plan_for(&uses, &[], &overrides, None, &[], &stale);
        assert_eq!(out.started.len(), 1);
        // A live lease held by this PC lets this PC run it.
        let own = |_r: &str| Some("PC-A".to_string());
        let out = plan_for(&uses, &[], &overrides, None, &[], &own);
        assert_eq!(out.started.len(), 1);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn four_runs_max_round_robin_starts_after_last_started() {
        let mut bases = Vec::new();
        let mut uses = Vec::new();
        let mut roots = Vec::new();
        for i in 0..5 {
            let (b, r) = queued_project(&format!("rr{i}"));
            uses.push(use_row(&r, 90_000 - i as u64 * 1_000));
            roots.push(r);
            bases.push(b);
        }
        let overrides = BTreeMap::new();
        let owner = |_r: &str| None;
        let out = plan_for(&uses, &[], &overrides, None, &[], &owner);
        assert_eq!(out.started.len(), 4, "parallel cap is 4");
        // All 4 hotspots are already running on the same tickets: next tick starts none.
        let running = running_of(&out);
        let out2 = plan_for(&uses, &[], &overrides, None, &running, &owner);
        assert!(out2.started.is_empty());
        // Free one slot (one run ends): the next tick starts exactly one run.
        let last = out.started.last().unwrap().root.clone();
        let run3 = running[0..3].to_vec();
        let out3 = plan_for(&uses, &[], &overrides, Some(&last), &run3, &owner);
        assert_eq!(out3.started.len(), 1);
        for b in bases {
            let _ = fs::remove_dir_all(b);
        }
    }

    #[test]
    fn building_factory_holds_a_run_and_needs_you_does_not_block_others() {
        let (base_b, build) = building_project("bld");
        let (base_n, needs) = temp_dir("needs").pipe(|base| {
            fs::create_dir_all(base.join("docs/tickets")).unwrap();
            folder::write_ticket(&base, &ticket("001", TicketStage::Spec, true)).unwrap();
            let root = root_text(&base);
            (base, root)
        });
        let (base_q, queued) = queued_project("queued");
        let uses = vec![
            use_row(&build, 90_000),
            use_row(&needs, 85_000),
            use_row(&queued, 80_000),
        ];
        let overrides = BTreeMap::new();
        let owner = |_r: &str| None;
        let out = plan_for(&uses, &[], &overrides, None, &[], &owner);
        assert!(out.runs.iter().any(|r| r.root == build && r.pc == "PC-A"));
        assert!(!out.runs.iter().any(|r| r.root == needs));
        assert!(out.started.iter().any(|r| r.root == queued));
        let _ = fs::remove_dir_all(base_b);
        let _ = fs::remove_dir_all(base_n);
        let _ = fs::remove_dir_all(base_q);
    }

    #[test]
    fn lease_claim_refuses_a_live_other_pc_and_releases_only_own() {
        let (base, _root) = queued_project("claim");
        let now = 2_000_000_000_000i64;
        assert!(ensure_lease(&base, "PC-A", now).unwrap());
        assert!(
            !ensure_lease(&base, "PC-B", now + 1_000)
                .unwrap_err()
                .is_empty()
        );
        let lease = crate::control::remote::factories::read_lease(&base).unwrap();
        assert_eq!(lease.pc, "PC-A", "PC-B must not overwrite a live lease");
        assert!(!release_if_ours(&base, "PC-B"));
        assert!(ensure_lease(&base, "PC-A", now + 31_000).is_ok());
        assert!(release_if_ours(&base, "PC-A"));
        assert!(!release_if_ours(&base, "PC-A"));
        assert!(ensure_lease(&base, "PC-B", now + 32_000).unwrap());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn peer_uses_come_from_fleet_snapshots_and_skip_zero_tokens() {
        let snap = crate::fleet::MachineSnapshot {
            machine_name: "PC-B".into(),
            updated_at: (NOW - HOUR) as i64,
            accounts: vec![
                crate::fleet::AccountSnapshot {
                    project: Some("C:/work/app".into()),
                    today_tokens: 12_000,
                    ..Default::default()
                },
                crate::fleet::AccountSnapshot {
                    project: Some("C:/work/cold".into()),
                    today_tokens: 0,
                    ..Default::default()
                },
            ],
            desktop: Some(crate::fleet::DesktopSnapshot {
                active_project: "C:/work/desk".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let uses = peer_uses_from_snapshots(&[("PC-B".into(), Some(snap))]);
        assert_eq!(uses.len(), 1);
        assert_eq!(uses[0].pc, "PC-B");
        assert_eq!(uses[0].prompt_tokens, 12_000);
        // Home PC auto picks the peer with the most recent use.
        let mut local_uses = vec![use_row("C:/work/app", 100_000)];
        local_uses[0].ts = NOW - 3 * HOUR;
        assert_eq!(
            factory::home_pc_for("C:/work/app", "PC-A", &local_uses, &uses, None),
            "PC-B"
        );
    }

    #[test]
    fn settings_default_takeover_off_away_after_10_and_round_trip() {
        let s = Settings::default();
        assert!(!s.takeover_when_away);
        assert_eq!(s.away_after_mins, 10);
        let on = Settings {
            takeover_when_away: true,
            away_after_mins: 30,
            ..Settings::default()
        };
        let text = serde_json::to_string(&on).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert!(back.takeover_when_away);
        assert_eq!(back.away_after_mins, 30);
        let old: Settings = serde_json::from_str(r#"{"theme":"unix"}"#).unwrap();
        assert!(!old.takeover_when_away);
        assert_eq!(old.away_after_mins, 10);
    }
}
