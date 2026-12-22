//! CORE-7 uptime strip: per-engine state from real local data only.
//!
//! The strip answers one question: which engine has headroom for the next task
//! right now? States are `Ready` (usable now), `Working` (busy on a task),
//! `Cooling` (a real quota guard paused this engine), `Limit` (a real usage
//! window is at 0% left) and `Unknown` (no readable signal, or not set up).
//! Nothing here guesses a limit or invents a percentage: every state comes
//! from a fact the caller read (settings, live tabs, the quota guard, the
//! desktop scan, the freecode reader, the Use this PC model list).
//!
//! `pick_next_engine` chooses the first `Ready` engine that has a start
//! action, in display order: Freebuff CLI, freecode, Use this PC. Freebuff
//! Desktop is a read-only monitor and is never picked.

/// How recent a freecode session update must be to count as `Working`.
pub const FREECODE_WORKING_MS: i64 = 3 * 60_000;

/// One engine state shown in the uptime strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineState {
    Ready,
    Working,
    Cooling,
    Limit,
    Unknown,
}

impl EngineState {
    /// Lower-case state word for pills, the log and CLI output.
    pub fn label(self) -> &'static str {
        match self {
            EngineState::Ready => "ready",
            EngineState::Working => "working",
            EngineState::Cooling => "cooling",
            EngineState::Limit => "limit",
            EngineState::Unknown => "unknown",
        }
    }
}

/// What "start next task" does for one engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineAction {
    /// Open the Freebuff CLI chat (human-started, gated).
    FreebuffCli,
    /// Open the freecode CLI terminal pane (real PTY).
    Freecode,
    /// Open the Use this PC computer-use panel.
    UsePc,
    /// No start action (read-only monitor).
    None,
}

impl EngineAction {
    /// Short action key used by the view and tests.
    pub fn id(self) -> &'static str {
        match self {
            EngineAction::FreebuffCli => "fb",
            EngineAction::Freecode => "fc",
            EngineAction::UsePc => "pc",
            EngineAction::None => "",
        }
    }
}

/// One row of the uptime strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineStatus {
    /// Stable id: `freebuff-cli`, `freecode`, `use-pc`, `freebuff-desktop`.
    pub id: &'static str,
    /// Short display name.
    pub label: &'static str,
    pub state: EngineState,
    /// One short line with the real fact behind the state.
    pub detail: String,
    pub action: EngineAction,
}

/// Facts read by the caller (Workbench poll) before building the strip.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UptimeFacts {
    /// Freebuff CLI slot 0 is on.
    pub fb_slot_on: bool,
    /// Freebuff fair-use acknowledgement is on.
    pub fb_ack: bool,
    /// A Freebuff CLI login file exists on this PC.
    pub fb_signed_in: bool,
    /// The quota guard paused Freebuff CLI after a real limit error on screen.
    pub fb_quota_paused: bool,
    /// A live Freebuff CLI tab is working now.
    pub fb_working: bool,
    /// Freebuff Desktop reader found its local data.
    pub desktop_found: bool,
    /// Freebuff Desktop has a signed-in account (or readable threads).
    pub desktop_signed_in: bool,
    /// A Freebuff Desktop thread is working now.
    pub desktop_working: bool,
    /// Freebuff Desktop thread count (shown in the detail line).
    pub desktop_threads: usize,
    /// freecode reader found local data.
    pub fc_found: bool,
    /// A real freecode CLI binary is on PATH.
    pub fc_cli_present: bool,
    /// A freecode account is signed in on the CLI or Desktop surface.
    pub fc_signed_in: bool,
    /// The newest freecode session update time (unix ms, 0 when none).
    pub fc_last_session_ms: i64,
    /// freecode usage window percent left (only when the cache exposes it).
    pub fc_usage_pct_left: Option<u8>,
    /// A Use this PC run is in progress.
    pub pc_busy: bool,
    /// Number of verified free vision+tool models listed for Use this PC.
    pub pc_models: usize,
    /// Last model-list error for Use this PC (empty when none).
    pub pc_models_error: String,
}

/// Build the four strip rows from real facts, newest `now` (unix ms).
pub fn build_statuses(f: &UptimeFacts, now: i64) -> Vec<EngineStatus> {
    let fb = if !f.fb_slot_on {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Unknown,
            detail: "slot off (CONFIG → PROVIDERS & FAIR USE)".into(),
            action: EngineAction::FreebuffCli,
        }
    } else if !f.fb_ack {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Unknown,
            detail: "fair-use acknowledgement off".into(),
            action: EngineAction::FreebuffCli,
        }
    } else if f.fb_quota_paused {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Cooling,
            detail: "quota pause after a limit error in the CLI".into(),
            action: EngineAction::FreebuffCli,
        }
    } else if f.fb_working {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Working,
            detail: "a Freebuff tab is working now".into(),
            action: EngineAction::FreebuffCli,
        }
    } else if f.fb_signed_in {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Ready,
            detail: "signed in · you start each tab".into(),
            action: EngineAction::FreebuffCli,
        }
    } else {
        EngineStatus {
            id: "freebuff-cli",
            label: "Freebuff CLI",
            state: EngineState::Unknown,
            detail: "not signed in".into(),
            action: EngineAction::FreebuffCli,
        }
    };

    let fc_working =
        f.fc_last_session_ms > 0 && now.saturating_sub(f.fc_last_session_ms) < FREECODE_WORKING_MS;
    let fc = if fc_working {
        EngineStatus {
            id: "freecode",
            label: "freecode",
            state: EngineState::Working,
            detail: "latest freecode session changed just now".into(),
            action: EngineAction::Freecode,
        }
    } else if f.fc_usage_pct_left == Some(0) {
        EngineStatus {
            id: "freecode",
            label: "freecode",
            state: EngineState::Limit,
            detail: "usage window is at 0% left".into(),
            action: EngineAction::Freecode,
        }
    } else if !f.fc_cli_present {
        EngineStatus {
            id: "freecode",
            label: "freecode",
            state: EngineState::Unknown,
            detail: if f.fc_signed_in || f.fc_found {
                "CLI not on PATH (Desktop reader only; no sends)".into()
            } else {
                "no CLI or local data found".into()
            },
            action: EngineAction::Freecode,
        }
    } else if !f.fc_signed_in {
        EngineStatus {
            id: "freecode",
            label: "freecode",
            state: EngineState::Unknown,
            detail: "CLI not signed in".into(),
            action: EngineAction::Freecode,
        }
    } else {
        let usage = match f.fc_usage_pct_left {
            Some(p) => format!(" · {p}% left"),
            None => String::new(),
        };
        EngineStatus {
            id: "freecode",
            label: "freecode",
            state: EngineState::Ready,
            detail: format!("signed in · real PTY sends{usage}"),
            action: EngineAction::Freecode,
        }
    };

    let pc = if f.pc_busy {
        EngineStatus {
            id: "use-pc",
            label: "Use this PC",
            state: EngineState::Working,
            detail: "agent run in progress".into(),
            action: EngineAction::UsePc,
        }
    } else if f.pc_models > 0 {
        EngineStatus {
            id: "use-pc",
            label: "Use this PC",
            state: EngineState::Ready,
            detail: format!("{} free vision+tool model(s) listed", f.pc_models),
            action: EngineAction::UsePc,
        }
    } else if !f.pc_models_error.trim().is_empty() {
        EngineStatus {
            id: "use-pc",
            label: "Use this PC",
            state: EngineState::Unknown,
            detail: "model list error".into(),
            action: EngineAction::UsePc,
        }
    } else {
        EngineStatus {
            id: "use-pc",
            label: "Use this PC",
            state: EngineState::Unknown,
            detail: "model list not loaded".into(),
            action: EngineAction::UsePc,
        }
    };

    let desktop = if !f.desktop_found {
        EngineStatus {
            id: "freebuff-desktop",
            label: "Freebuff Desktop",
            state: EngineState::Unknown,
            detail: "not found on this PC".into(),
            action: EngineAction::None,
        }
    } else if f.desktop_working {
        EngineStatus {
            id: "freebuff-desktop",
            label: "Freebuff Desktop",
            state: EngineState::Working,
            detail: format!("thread working · {} threads · read-only", f.desktop_threads),
            action: EngineAction::None,
        }
    } else if f.desktop_signed_in {
        EngineStatus {
            id: "freebuff-desktop",
            label: "Freebuff Desktop",
            state: EngineState::Ready,
            detail: format!("read-only monitor · {} threads", f.desktop_threads),
            action: EngineAction::None,
        }
    } else {
        EngineStatus {
            id: "freebuff-desktop",
            label: "Freebuff Desktop",
            state: EngineState::Unknown,
            detail: "not signed in · read-only monitor".into(),
            action: EngineAction::None,
        }
    };

    vec![fb, fc, pc, desktop]
}

/// First engine with headroom for the next task: `Ready` with a start action,
/// in strip order (Freebuff CLI, freecode, Use this PC). Desktop is skipped.
pub fn pick_next_engine(statuses: &[EngineStatus]) -> Option<&EngineStatus> {
    statuses
        .iter()
        .find(|s| s.state == EngineState::Ready && s.action != EngineAction::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready_all() -> UptimeFacts {
        UptimeFacts {
            fb_slot_on: true,
            fb_ack: true,
            fb_signed_in: true,
            fb_quota_paused: false,
            fb_working: false,
            desktop_found: true,
            desktop_signed_in: true,
            desktop_working: false,
            desktop_threads: 3,
            fc_found: true,
            fc_cli_present: true,
            fc_signed_in: true,
            fc_last_session_ms: 0,
            fc_usage_pct_left: None,
            pc_busy: false,
            pc_models: 2,
            pc_models_error: String::new(),
        }
    }

    #[test]
    fn all_ready_has_four_rows_and_picks_freebuff_first() {
        let st = build_statuses(&ready_all(), 1_000_000);
        assert_eq!(st.len(), 4);
        assert_eq!(
            st.iter().map(|s| s.id).collect::<Vec<_>>(),
            vec!["freebuff-cli", "freecode", "use-pc", "freebuff-desktop"]
        );
        assert!(st.iter().all(|s| s.state == EngineState::Ready));
        assert_eq!(st[1].detail, "signed in · real PTY sends");
        let next = pick_next_engine(&st).unwrap();
        assert_eq!(next.id, "freebuff-cli");
        assert_eq!(next.action, EngineAction::FreebuffCli);
    }

    #[test]
    fn freebuff_states_follow_real_facts() {
        let mut f = ready_all();
        f.fb_slot_on = false;
        assert_eq!(build_statuses(&f, 0)[0].state, EngineState::Unknown);
        f.fb_slot_on = true;
        f.fb_ack = false;
        assert_eq!(build_statuses(&f, 0)[0].state, EngineState::Unknown);
        f.fb_ack = true;
        f.fb_quota_paused = true;
        let st = build_statuses(&f, 0);
        assert_eq!(st[0].state, EngineState::Cooling);
        // A cooling Freebuff CLI is skipped; freecode is next.
        assert_eq!(pick_next_engine(&st).unwrap().id, "freecode");
        f.fb_quota_paused = false;
        f.fb_working = true;
        let st = build_statuses(&f, 0);
        assert_eq!(st[0].state, EngineState::Working);
        assert_eq!(pick_next_engine(&st).unwrap().id, "freecode");
        f.fb_working = false;
        f.fb_signed_in = false;
        assert_eq!(build_statuses(&f, 0)[0].state, EngineState::Unknown);
        assert_eq!(build_statuses(&f, 0)[0].detail, "not signed in");
    }

    #[test]
    fn freecode_states_follow_real_facts() {
        let now = 10_000_000;
        let mut f = ready_all();
        // A recent session update means Working, even when usage is unknown.
        f.fc_last_session_ms = now - 60_000;
        let st = build_statuses(&f, now);
        assert_eq!(st[1].state, EngineState::Working);
        // An old update is not Working.
        f.fc_last_session_ms = now - FREECODE_WORKING_MS - 1;
        let st = build_statuses(&f, now);
        assert_eq!(st[1].state, EngineState::Ready);
        // 0% left with no recent session is Limit; the next ready engine is
        // Freebuff CLI (still ready in these facts), not the limited freecode.
        f.fc_usage_pct_left = Some(0);
        let st = build_statuses(&f, now);
        assert_eq!(st[1].state, EngineState::Limit);
        assert_eq!(pick_next_engine(&st).unwrap().id, "freebuff-cli");
        // Some percent left is shown, never invented when None.
        f.fc_usage_pct_left = Some(62);
        let st = build_statuses(&f, now);
        assert!(st[1].detail.contains("62% left"));
        f.fc_usage_pct_left = None;
        assert!(!build_statuses(&f, now)[1].detail.contains('%'));
        // No CLI: Unknown and says the Desktop reader cannot send.
        f.fc_cli_present = false;
        let st = build_statuses(&f, now);
        assert_eq!(st[1].state, EngineState::Unknown);
        assert!(st[1].detail.contains("CLI not on PATH"));
        assert_eq!(pick_next_engine(&st).unwrap().id, "freebuff-cli");
        // CLI present but not signed in: Unknown.
        f.fc_cli_present = true;
        f.fc_signed_in = false;
        assert_eq!(build_statuses(&f, now)[1].state, EngineState::Unknown);
        assert_eq!(build_statuses(&f, now)[1].detail, "CLI not signed in");
    }

    #[test]
    fn use_pc_and_desktop_are_never_started_by_next() {
        let mut f = ready_all();
        f.fb_signed_in = false;
        f.fc_cli_present = false;
        // Only Use this PC is Ready.
        let st = build_statuses(&f, 0);
        assert_eq!(pick_next_engine(&st).unwrap().id, "use-pc");
        f.pc_busy = true;
        let st = build_statuses(&f, 0);
        assert_eq!(st[2].state, EngineState::Working);
        // Desktop is Ready but has no start action: nothing is picked.
        assert_eq!(st[3].state, EngineState::Ready);
        assert!(pick_next_engine(&st).is_none());
        f.pc_busy = false;
        f.pc_models = 0;
        f.pc_models_error = "network down".into();
        let st = build_statuses(&f, 0);
        assert_eq!(st[2].state, EngineState::Unknown);
        assert_eq!(st[2].detail, "model list error");
        f.pc_models_error.clear();
        let st = build_statuses(&f, 0);
        assert_eq!(st[2].detail, "model list not loaded");
    }

    #[test]
    fn desktop_monitor_and_missing_data() {
        let mut f = ready_all();
        f.desktop_working = true;
        let st = build_statuses(&f, 0);
        assert_eq!(st[3].state, EngineState::Working);
        assert!(st[3].detail.contains("read-only"));
        f.desktop_found = false;
        let st = build_statuses(&f, 0);
        assert_eq!(st[3].state, EngineState::Unknown);
        assert_eq!(st[3].action, EngineAction::None);
        f.desktop_found = true;
        f.desktop_working = false;
        f.desktop_signed_in = false;
        let st = build_statuses(&f, 0);
        assert_eq!(st[3].state, EngineState::Unknown);
    }

    #[test]
    fn state_labels_are_stable() {
        assert_eq!(EngineState::Ready.label(), "ready");
        assert_eq!(EngineState::Working.label(), "working");
        assert_eq!(EngineState::Cooling.label(), "cooling");
        assert_eq!(EngineState::Limit.label(), "limit");
        assert_eq!(EngineState::Unknown.label(), "unknown");
        assert_eq!(EngineAction::FreebuffCli.id(), "fb");
        assert_eq!(EngineAction::Freecode.id(), "fc");
        assert_eq!(EngineAction::UsePc.id(), "pc");
        assert_eq!(EngineAction::None.id(), "");
    }
}
