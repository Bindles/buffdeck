//! Real agent stats for the ONE BOARD and TEAM views (P3 AGENT-STATS-1).
//!
//! Sources (read-only, never guessed):
//! - Freebuff chats: `freebuff_queue::scan` (running / waiting / done chats).
//! - freecode lanes: lane state files in the `workers` snapshot.
//! - local CLIs: installed/active state from the `workers` snapshot.
//!
//! A count is `None` when its source keeps no readable record; it shows as
//! `unknown`, never as 0. Local CLIs keep no run history, so their finished
//! count stays unknown and is named in the totals line.

use crate::board::{Board, TicketStage};
use crate::folder::TicketFile;
use crate::freebuff_queue::{ChatState, FreebuffQueueData};
use crate::workers::{SlotKind, SlotState, WorkerSlot, WorkersSnapshot};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const UNKNOWN: &str = "unknown";

/// One agent lane: a kind of worker with its own counts and current work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentLane {
    pub id: &'static str,
    pub name: &'static str,
    /// `running`, `waiting`, `idle` or `unknown`.
    pub state: &'static str,
    pub running: Option<u32>,
    pub waiting: Option<u32>,
    pub done_today: Option<u32>,
    pub last_activity_ms: Option<i64>,
    /// Titles of work the lane is on now or is blocked on.
    pub work: Vec<String>,
    /// Plain words about what the source records.
    pub detail: String,
}

impl AgentLane {
    pub fn pill(&self) -> &'static str {
        match self.state {
            "running" => "RUNNING",
            "waiting" => "WAITING",
            "idle" => "IDLE",
            _ => "UNKNOWN",
        }
    }

    /// `running 1 · waiting 0 · done today unknown · last activity 2m ago`.
    pub fn counts_line(&self, now_ms: i64) -> String {
        format!(
            "running {} · waiting {} · done today {} · last activity {}",
            count(self.running),
            count(self.waiting),
            count(self.done_today),
            last_activity(self.last_activity_ms, now_ms)
        )
    }

    /// Short form for one-line summaries: `Freebuff chats 1/0/unknown`.
    pub fn brief(&self) -> String {
        format!(
            "{} {}/{}/{}",
            self.name,
            count(self.running),
            count(self.waiting),
            count(self.done_today)
        )
    }

    /// Engine words a ticket's `engine` field may use for this lane.
    fn engine_words(&self) -> &'static [&'static str] {
        match self.id {
            "freebuff" => &["freebuff"],
            "lanes" => &["freecode", "lane"],
            _ => &["cli", "local"],
        }
    }

    /// True when this lane is on, or blocked on, the ticket's work.
    pub fn matches(&self, t: &TicketFile) -> bool {
        let title = norm(&t.title);
        if title.chars().count() >= 4 {
            for w in &self.work {
                let w = norm(w);
                if w.chars().count() >= 4
                    && (w == title || w.contains(&title) || title.contains(&w))
                {
                    return true;
                }
            }
        }
        t.engine.as_deref().is_some_and(|e| {
            let e = e.to_ascii_lowercase();
            self.engine_words().iter().any(|w| e.contains(w))
        })
    }
}

/// Agent totals plus per-lane counts. `None` is unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentStats {
    pub lanes: Vec<AgentLane>,
    pub running: Option<u32>,
    pub waiting: Option<u32>,
    pub done_today: Option<u32>,
    /// Lanes that keep no finished count (their done today is unknown).
    pub done_unknown: Vec<&'static str>,
    pub notes: Vec<String>,
}

impl AgentStats {
    /// `running 3 · waiting 1 · done today 2 (unknown: Local CLIs)`.
    pub fn totals_line(&self) -> String {
        let mut s = format!(
            "running {} · waiting {} · done today {}",
            count(self.running),
            count(self.waiting),
            count(self.done_today)
        );
        if self.done_today.is_some() && !self.done_unknown.is_empty() {
            s.push_str(&format!(" (unknown: {})", self.done_unknown.join(", ")));
        }
        s
    }

    /// `Freebuff chats 1/0/unknown · Freecode lanes 2/1/1 · Local CLIs 0/0/unknown`.
    pub fn lanes_line(&self) -> String {
        self.lanes
            .iter()
            .map(AgentLane::brief)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// One plain line for the BOARD and `state.md`: totals plus per-lane briefs.
    pub fn running_line(&self) -> String {
        format!("{} · {}", self.totals_line(), self.lanes_line())
    }

    /// The lane that is on, or blocked on, this ticket's work (if any).
    pub fn lane_for<'a>(&'a self, t: &TicketFile) -> Option<&'a AgentLane> {
        self.lanes
            .iter()
            .find(|l| (l.running.unwrap_or(0) > 0 || l.waiting.unwrap_or(0) > 0) && l.matches(t))
    }
}

fn norm(text: &str) -> String {
    text.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn count(v: Option<u32>) -> String {
    v.map(|n| n.to_string())
        .unwrap_or_else(|| UNKNOWN.to_string())
}

fn last_activity(ms: Option<i64>, now_ms: i64) -> String {
    match ms.filter(|m| *m > 0) {
        Some(ms) => format!("{} ago", crate::workers::fmt_age((now_ms - ms).max(0))),
        None => UNKNOWN.to_string(),
    }
}

/// Local midnight for `now_ms`, in milliseconds.
fn start_of_today_ms(now_ms: i64) -> i64 {
    use chrono::{Local, TimeZone};
    let Some(now) = Local.timestamp_millis_opt(now_ms).single() else {
        return now_ms - 86_400_000;
    };
    now.date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|n| n.and_local_timezone(Local).single())
        .map(|d| d.timestamp_millis())
        .unwrap_or(now_ms - 86_400_000)
}

fn lane_state(running: u32, waiting: u32) -> &'static str {
    if running > 0 {
        "running"
    } else if waiting > 0 {
        "waiting"
    } else {
        "idle"
    }
}

fn sum_all(lanes: &[AgentLane], f: impl Fn(&AgentLane) -> Option<u32>) -> Option<u32> {
    let mut total = 0u32;
    for lane in lanes {
        total = total.checked_add(f(lane)?)?;
    }
    Some(total)
}

/// Build agent stats from the real source snapshots. Pure.
pub fn build(snap: &WorkersSnapshot, fb: &FreebuffQueueData, now_ms: i64) -> AgentStats {
    let day_start = start_of_today_ms(now_ms);
    let mut lanes = Vec::new();

    // 1. Freebuff chats (Desktop threads and CLI sessions).
    let fb_found = fb.desktop_found || fb.cli_found;
    let mut fb_lane = AgentLane {
        id: "freebuff",
        name: "Freebuff chats",
        state: UNKNOWN,
        running: None,
        waiting: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: if fb_found {
            "from Freebuff Desktop and CLI chat state".into()
        } else {
            "Freebuff chat state not found on this PC".into()
        },
    };
    if fb_found {
        let running = fb.count(ChatState::Running) as u32;
        let waiting = fb.count(ChatState::Waiting) as u32;
        let done: Vec<_> = fb
            .chats
            .iter()
            .filter(|c| c.state == ChatState::Done)
            .collect();
        let timed = done.iter().filter(|c| c.updated_at > 0).count();
        fb_lane.done_today = if timed == done.len() {
            Some(done.iter().filter(|c| c.updated_at >= day_start).count() as u32)
        } else {
            None
        };
        fb_lane.last_activity_ms = fb
            .chats
            .iter()
            .map(|c| c.updated_at)
            .filter(|t| *t > 0)
            .max();
        fb_lane.running = Some(running);
        fb_lane.waiting = Some(waiting);
        fb_lane.state = lane_state(running, waiting);
        fb_lane.work = fb
            .chats
            .iter()
            .filter(|c| matches!(c.state, ChatState::Running | ChatState::Waiting))
            .map(|c| {
                if c.title.trim().is_empty() {
                    c.project.clone()
                } else {
                    c.title.clone()
                }
            })
            .filter(|t| !t.trim().is_empty())
            .collect();
    }
    lanes.push(fb_lane);

    // 2. freecode lanes (lane list plus lane state files).
    let lane_slots: Vec<&WorkerSlot> = snap
        .slots
        .iter()
        .filter(|s| s.kind == SlotKind::Lane)
        .collect();
    let mut lanes_lane = AgentLane {
        id: "lanes",
        name: "Freecode lanes",
        state: UNKNOWN,
        running: None,
        waiting: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: String::new(),
    };
    if lane_slots.is_empty() {
        lanes_lane.detail = "no freecode lane list or lane state files on this PC".into();
    } else {
        let busy = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Busy)
            .count() as u32;
        let waiting = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Waiting)
            .count() as u32;
        let unknown_n = lane_slots
            .iter()
            .filter(|s| s.state == SlotState::Unknown)
            .count();
        let done: Vec<&&WorkerSlot> = lane_slots
            .iter()
            .filter(|s| s.detail == "last run done")
            .collect();
        let untimed = done.iter().any(|s| s.sort_ms <= 0 && s.age_ms.is_none());
        lanes_lane.done_today = if unknown_n > 0 || untimed {
            None
        } else {
            Some(done.iter().filter(|s| s.sort_ms >= day_start).count() as u32)
        };
        lanes_lane.last_activity_ms = lane_slots
            .iter()
            .map(|s| s.sort_ms)
            .filter(|t| *t > 0)
            .max();
        lanes_lane.running = Some(busy);
        lanes_lane.waiting = Some(waiting);
        lanes_lane.state = if unknown_n == lane_slots.len() {
            UNKNOWN
        } else {
            lane_state(busy, waiting)
        };
        lanes_lane.work = lane_slots
            .iter()
            .filter(|s| matches!(s.state, SlotState::Busy | SlotState::Waiting))
            .map(|s| s.title.clone())
            .filter(|t| !t.trim().is_empty())
            .collect();
        lanes_lane.detail = format!("from {} lane state file(s)", lane_slots.len());
        if unknown_n > 0 {
            lanes_lane
                .detail
                .push_str(&format!(" · {} lane state unknown", unknown_n));
        }
    }
    lanes.push(lanes_lane);

    // 3. Local CLIs (installed and active from PATH and the process list).
    let cli_slots: Vec<&WorkerSlot> = snap
        .slots
        .iter()
        .filter(|s| s.kind == SlotKind::Cli)
        .collect();
    let mut cli_lane = AgentLane {
        id: "clis",
        name: "Local CLIs",
        state: UNKNOWN,
        running: None,
        waiting: None,
        done_today: None,
        last_activity_ms: None,
        work: Vec::new(),
        detail: String::new(),
    };
    if cli_slots.is_empty() {
        cli_lane.detail = "no local CLI definitions on this PC".into();
    } else {
        let proc_unknown = cli_slots.iter().any(|s| s.state == SlotState::Unknown);
        let busy = cli_slots
            .iter()
            .filter(|s| s.state == SlotState::Busy)
            .count() as u32;
        let waiting = cli_slots
            .iter()
            .filter(|s| s.state == SlotState::Waiting)
            .count() as u32;
        cli_lane.running = if proc_unknown { None } else { Some(busy) };
        cli_lane.waiting = Some(waiting);
        // Local CLIs keep no run history: the finished count stays unknown.
        cli_lane.done_today = None;
        cli_lane.state = if proc_unknown {
            UNKNOWN
        } else {
            lane_state(busy, waiting)
        };
        cli_lane.work = cli_slots
            .iter()
            .filter(|s| matches!(s.state, SlotState::Busy | SlotState::Waiting))
            .map(|s| s.sent_title.clone())
            .filter(|t| !t.trim().is_empty())
            .collect();
        cli_lane.detail =
            "active runs from the process list · finished count unknown (local CLIs keep no run history)"
                .into();
    }
    lanes.push(cli_lane);

    let running = sum_all(&lanes, |l| l.running);
    let waiting = sum_all(&lanes, |l| l.waiting);
    let done_known: Vec<&AgentLane> = lanes.iter().filter(|l| l.done_today.is_some()).collect();
    let done_today = if done_known.is_empty() {
        None
    } else {
        Some(done_known.iter().filter_map(|l| l.done_today).sum())
    };
    let done_unknown = lanes
        .iter()
        .filter(|l| l.done_today.is_none())
        .map(|l| l.name)
        .collect();
    AgentStats {
        lanes,
        running,
        waiting,
        done_today,
        done_unknown,
        notes: snap.notes.clone(),
    }
}

/// Live stats from the real sources, cached for 2 seconds (same cadence as
/// the workers snapshot).
pub fn scan(now_ms: i64) -> AgentStats {
    static CACHE: OnceLock<Mutex<(Instant, String, AgentStats)>> = OnceLock::new();
    let key = format!(
        "{}|{}|{}",
        crate::workers::fleet_dir().display(),
        crate::config::buffdeck_home().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let cell = CACHE.get_or_init(|| {
        Mutex::new((
            Instant::now() - Duration::from_secs(30),
            String::new(),
            AgentStats::default(),
        ))
    });
    if let Ok(g) = cell.lock()
        && g.1 == key
        && g.0.elapsed() < Duration::from_secs(2)
    {
        return g.2.clone();
    }
    let snap = crate::workers::scan(now_ms);
    let fb = crate::freebuff_queue::scan();
    let stats = build(&snap, &fb, now_ms);
    if let Ok(mut g) = cell.lock() {
        *g = (Instant::now(), key, stats.clone());
    }
    stats
}

fn stage_label(stage: TicketStage) -> &'static str {
    match stage {
        TicketStage::Inbox | TicketStage::Grilling => "ANSWER QUESTIONS",
        TicketStage::Spec => "APPROVE SPEC",
        TicketStage::Tickets => "START BUILDING",
        TicketStage::Building => "WATCH BUILDING",
        TicketStage::Review => "REVIEW & FINISH",
        TicketStage::Done => "ALL DONE",
    }
}

/// Next card on the board follows the agent with the most relevant work:
/// a blocked (waiting) lane's card first, then a running lane's card, then
/// the plain stage order from `views_one::next_action`.
pub fn next_action(board: &Board, stats: &AgentStats) -> (&'static str, Option<String>) {
    for blocked_pass in [true, false] {
        for lane in &stats.lanes {
            let blocked = lane.running.unwrap_or(0) == 0 && lane.waiting.unwrap_or(0) > 0;
            let busy = lane.running.unwrap_or(0) > 0;
            if blocked_pass != blocked || (!blocked && !busy) {
                continue;
            }
            let found = board
                .tickets
                .iter()
                .find(|t| t.stage != TicketStage::Done && lane.matches(t));
            if let Some(t) = found {
                let label = if blocked {
                    "ANSWER QUESTIONS"
                } else {
                    stage_label(t.stage)
                };
                return (label, Some(t.id.clone()));
            }
        }
    }
    crate::views_one::next_action(board)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::freebuff_queue::FreebuffChat;

    fn slot(
        kind: SlotKind,
        name: &str,
        state: SlotState,
        title: &str,
        detail: &str,
        sort_ms: i64,
    ) -> WorkerSlot {
        WorkerSlot {
            id: name.to_ascii_lowercase(),
            kind,
            name: name.into(),
            title: title.into(),
            state,
            attempt: None,
            project: String::new(),
            folder: String::new(),
            detail: detail.into(),
            message: String::new(),
            age_ms: None,
            sort_ms,
            job_file: String::new(),
            sent_title: title.into(),
            lane_name: String::new(),
            aliases: Vec::new(),
            installed: Some(true),
            active: None,
            reserve: false,
            order: 0,
            pc: String::new(),
            pc_label: String::new(),
        }
    }

    fn chat(id: &str, title: &str, state: ChatState, updated_at: i64) -> FreebuffChat {
        FreebuffChat {
            id: id.into(),
            title: title.into(),
            state,
            updated_at,
            ..Default::default()
        }
    }

    fn ticket(id: &str, title: &str, stage: TicketStage, engine: Option<&str>) -> TicketFile {
        TicketFile {
            id: id.into(),
            title: title.into(),
            stage,
            spec: None,
            depends_on: Vec::new(),
            engine: engine.map(str::to_string),
            run: None,
            attempts: 0,
            needs_human: false,
        }
    }

    #[test]
    fn counts_come_from_real_sources_and_sum_up() {
        let now_ms = crate::util::now_ms();
        let day_start = start_of_today_ms(now_ms);
        // Pin the probe instant a safe distance past local midnight so the
        // "done today" fixture timestamps (the done chat and the done lane
        // slot, offsets of 1 s and 30 s) stay inside the current day no
        // matter when the test runs.
        let now_ms = day_start + 3_600_000;
        let fb = FreebuffQueueData {
            desktop_found: true,
            chats: vec![
                chat("c1", "Fix login", ChatState::Running, now_ms - 120_000),
                chat("c2", "Write docs", ChatState::Waiting, now_ms - 60_000),
                chat("c3", "Ship it", ChatState::Done, now_ms - 1_000),
                chat("c4", "Old task", ChatState::Done, day_start - 60_000),
            ],
            ..Default::default()
        };
        let snap = WorkersSnapshot {
            slots: vec![
                slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Fix login",
                    "",
                    now_ms - 5_000,
                ),
                slot(
                    SlotKind::Lane,
                    "j-22",
                    SlotState::Waiting,
                    "Other job",
                    "",
                    now_ms - 9_000,
                ),
                slot(
                    SlotKind::Lane,
                    "j-23",
                    SlotState::Free,
                    "",
                    "last run done",
                    now_ms - 30_000,
                ),
                slot(
                    SlotKind::Lane,
                    "j-24",
                    SlotState::Free,
                    "",
                    "last run failed",
                    now_ms - 40_000,
                ),
                slot(
                    SlotKind::Cli,
                    "Codex CLI",
                    SlotState::Busy,
                    "Doc task",
                    "",
                    0,
                ),
                slot(SlotKind::Cli, "Claude Code", SlotState::Free, "", "", 0),
            ],
            ..Default::default()
        };
        let stats = build(&snap, &fb, now_ms);
        let fb_lane = &stats.lanes[0];
        assert_eq!(fb_lane.running, Some(1));
        assert_eq!(fb_lane.waiting, Some(1));
        assert_eq!(fb_lane.done_today, Some(1));
        assert_eq!(fb_lane.last_activity_ms, Some(now_ms - 1_000));
        assert_eq!(fb_lane.state, "running");
        assert_eq!(
            fb_lane.work,
            vec!["Fix login".to_string(), "Write docs".to_string()]
        );
        let lanes_lane = &stats.lanes[1];
        assert_eq!(lanes_lane.running, Some(1));
        assert_eq!(lanes_lane.waiting, Some(1));
        assert_eq!(lanes_lane.done_today, Some(1));
        assert_eq!(lanes_lane.last_activity_ms, Some(now_ms - 5_000));
        let cli_lane = &stats.lanes[2];
        assert_eq!(cli_lane.running, Some(1));
        assert_eq!(cli_lane.waiting, Some(0));
        assert_eq!(cli_lane.done_today, None);
        assert_eq!(cli_lane.last_activity_ms, None);
        assert_eq!(cli_lane.state, "running");
        assert_eq!(cli_lane.work, vec!["Doc task".to_string()]);
        // Totals: true sums from known lanes, unknown finished count stays visible.
        assert_eq!(stats.running, Some(3));
        assert_eq!(stats.waiting, Some(2));
        assert_eq!(stats.done_today, Some(2));
        assert_eq!(stats.done_unknown, vec!["Local CLIs"]);
        assert_eq!(
            stats.totals_line(),
            "running 3 · waiting 2 · done today 2 (unknown: Local CLIs)"
        );
        assert!(
            stats.lanes_line().contains("Freebuff chats 1/1/1"),
            "{}",
            stats.lanes_line()
        );
        assert!(stats.lanes_line().contains("Freecode lanes 1/1/1"));
        assert!(stats.lanes_line().contains("Local CLIs 1/0/unknown"));
        let cli_counts = cli_lane.counts_line(now_ms);
        assert!(cli_counts.contains("done today unknown"), "{}", cli_counts);
        assert!(
            cli_counts.contains("last activity unknown"),
            "{}",
            cli_counts
        );
        let fb_counts = fb_lane.counts_line(now_ms);
        assert!(
            fb_counts.contains("last activity under 1m ago"),
            "{}",
            fb_counts
        );
    }

    #[test]
    fn missing_sources_stay_unknown_never_zero() {
        let now_ms = crate::util::now_ms();
        let stats = build(
            &WorkersSnapshot::default(),
            &FreebuffQueueData::default(),
            now_ms,
        );
        assert_eq!(stats.running, None);
        assert_eq!(stats.waiting, None);
        assert_eq!(stats.done_today, None);
        assert_eq!(
            stats.totals_line(),
            "running unknown · waiting unknown · done today unknown"
        );
        for lane in &stats.lanes {
            assert_eq!(lane.running, None, "{}", lane.name);
            assert_eq!(lane.waiting, None, "{}", lane.name);
            assert_eq!(lane.done_today, None, "{}", lane.name);
            assert_eq!(lane.state, "unknown");
            assert!(
                lane.counts_line(now_ms).contains("unknown"),
                "{}",
                lane.name
            );
        }
        assert!(
            stats
                .lanes_line()
                .contains("Freebuff chats unknown/unknown/unknown")
        );
        // A found source with no chats is a true zero count, but activity stays unknown.
        let fb = FreebuffQueueData {
            desktop_found: true,
            ..Default::default()
        };
        let stats = build(&WorkersSnapshot::default(), &fb, now_ms);
        let lane = &stats.lanes[0];
        assert_eq!(lane.running, Some(0));
        assert_eq!(lane.waiting, Some(0));
        assert_eq!(lane.done_today, Some(0));
        assert_eq!(lane.state, "idle");
        let line = lane.counts_line(now_ms);
        assert!(line.contains("last activity unknown"), "{}", line);
    }

    #[test]
    fn unreadable_sources_make_their_counts_unknown() {
        let now_ms = crate::util::now_ms();
        let fb = FreebuffQueueData::default();
        let snap = WorkersSnapshot {
            slots: vec![
                slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Job",
                    "",
                    now_ms - 1_000,
                ),
                slot(SlotKind::Lane, "j-22", SlotState::Unknown, "", "", 0),
                slot(SlotKind::Cli, "Codex CLI", SlotState::Unknown, "", "", 0),
            ],
            ..Default::default()
        };
        let stats = build(&snap, &fb, now_ms);
        let lanes_lane = &stats.lanes[1];
        assert_eq!(lanes_lane.running, Some(1));
        assert_eq!(lanes_lane.done_today, None);
        assert!(
            lanes_lane.detail.contains("lane state unknown"),
            "{}",
            lanes_lane.detail
        );
        let cli_lane = &stats.lanes[2];
        assert_eq!(cli_lane.running, None);
        assert_eq!(cli_lane.state, "unknown");
        // Totals are unknown when any lane cannot be read.
        assert_eq!(stats.running, None);
        assert_eq!(stats.waiting, None);
    }

    #[test]
    fn next_action_follows_blocked_then_running_agent_card() {
        let board = crate::board::from_tickets(vec![
            ticket("001", "Idea one", TicketStage::Grilling, None),
            ticket("002", "Fix login", TicketStage::Building, None),
            ticket("003", "Polish view", TicketStage::Spec, None),
        ]);
        // Plain order without agent data.
        let empty = build(
            &WorkersSnapshot::default(),
            &FreebuffQueueData::default(),
            0,
        );
        assert_eq!(
            next_action(&board, &empty),
            ("ANSWER QUESTIONS", Some("001".into()))
        );
        // A blocked lane's card comes first.
        let mut blocked = empty.clone();
        blocked.lanes[1].waiting = Some(1);
        blocked.lanes[1].running = Some(0);
        blocked.lanes[1].state = "waiting";
        blocked.lanes[1].work = vec!["Fix login".into()];
        assert_eq!(
            next_action(&board, &blocked),
            ("ANSWER QUESTIONS", Some("002".into()))
        );
        assert_eq!(
            blocked.lane_for(&board.tickets[1]).map(|l| l.name),
            Some("Freecode lanes")
        );
        assert!(blocked.lane_for(&board.tickets[0]).is_none());
        // A running lane's card follows with its stage label.
        let mut running = empty.clone();
        running.lanes[1].running = Some(1);
        running.lanes[1].waiting = Some(0);
        running.lanes[1].state = "running";
        running.lanes[1].work = vec!["Fix login".into()];
        assert_eq!(
            next_action(&board, &running),
            ("WATCH BUILDING", Some("002".into()))
        );
        // Finished cards are skipped and the plain order returns.
        let done_board =
            crate::board::from_tickets(vec![ticket("009", "Fix login", TicketStage::Done, None)]);
        assert_eq!(next_action(&done_board, &running), ("ALL DONE", None));
        // Ticket engine also links a lane to a card.
        let engine_board = crate::board::from_tickets(vec![ticket(
            "004",
            "Other work",
            TicketStage::Tickets,
            Some("freecode"),
        )]);
        let stats = build(
            &WorkersSnapshot {
                slots: vec![slot(
                    SlotKind::Lane,
                    "j-21",
                    SlotState::Busy,
                    "Unrelated",
                    "",
                    10,
                )],
                ..Default::default()
            },
            &FreebuffQueueData::default(),
            0,
        );
        assert_eq!(
            next_action(&engine_board, &stats),
            ("START BUILDING", Some("004".into()))
        );
    }
}
