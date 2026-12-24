//! Unified free supply pool (ONE-SPEC §8, D19; ONE-KANBAN SUPPLY-1).
#![allow(dead_code)]

use crate::config::Settings;
use crate::providers::ProviderId;
use crate::uptime::{EngineState, EngineStatus};

pub const FREE_POOL_TARGET: usize = 3;
pub const ACTIVITY_MOVED: &str = "Buffy moved to another free source.";
pub const DEFAULT_COOL_MS: i64 = 15 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EngineId {
    Freebuff,
    Freecode,
    Hosted,
    Provider(u8),
}

impl EngineId {
    pub fn key(self) -> String {
        match self {
            EngineId::Freebuff => "freebuff".into(),
            EngineId::Freecode => "freecode".into(),
            EngineId::Hosted => "hosted".into(),
            EngineId::Provider(i) => format!("provider-{i}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyState {
    Ready,
    Working,
    Limit,
    Cooling,
    Off,
    Unknown,
}

impl SupplyState {
    pub fn label(self) -> &'static str {
        match self {
            SupplyState::Ready => "ready",
            SupplyState::Working => "working",
            SupplyState::Limit => "limit",
            SupplyState::Cooling => "cooling",
            SupplyState::Off => "off",
            SupplyState::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplySource {
    pub engine: EngineId,
    pub name: String,
    pub state: SupplyState,
    pub paid: bool,
    pub reset_at: Option<i64>,
    pub leased_pc: Option<String>,
}

impl SupplySource {
    pub fn new(engine: EngineId, name: &str, state: SupplyState) -> Self {
        Self {
            engine,
            name: name.to_string(),
            state,
            paid: false,
            reset_at: None,
            leased_pc: None,
        }
    }

    pub fn paid(engine: EngineId, name: &str) -> Self {
        Self {
            paid: true,
            ..Self::new(engine, name, SupplyState::Ready)
        }
    }

    pub fn cooling(engine: EngineId, name: &str, reset_at: i64) -> Self {
        Self {
            reset_at: Some(reset_at),
            ..Self::new(engine, name, SupplyState::Cooling)
        }
    }

    pub fn leased(pc: &str, engine: EngineId, name: &str) -> Self {
        Self {
            leased_pc: Some(pc.to_string()),
            ..Self::new(engine, name, SupplyState::Ready)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrewChoice {
    pub engine: EngineId,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrewMove {
    pub next: Option<CrewChoice>,
    pub activity: Option<String>,
    pub needs_you: bool,
    pub waiting_reset_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RotateOutcome {
    pub next: Option<usize>,
    pub activity: Option<String>,
    pub needs_you: bool,
    pub waiting_reset_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResumeOutcome {
    pub resumed: Vec<usize>,
    pub next: Option<usize>,
}

/// Ready free sources only; a paid row is never part of the pool.
pub fn free_pool(sources: &[SupplySource]) -> Vec<SupplySource> {
    sources
        .iter()
        .filter(|s| !s.paid && s.state == SupplyState::Ready)
        .cloned()
        .collect()
}

/// Ready free sources in crew order: non-Freebuff first, Freebuff last.
pub fn order_for(sources: &[SupplySource], _preset: &str) -> Vec<SupplySource> {
    let mut ordered = free_pool(sources);
    ordered.sort_by_key(|s| s.engine == EngineId::Freebuff);
    ordered
}

/// Up to four crew roles on distinct engines: lead, companion, two fallbacks.
pub fn crew_plan(
    _step: &str,
    sources: &[SupplySource],
    preset: &str,
    _now: i64,
) -> Vec<CrewChoice> {
    let mut seen = std::collections::BTreeSet::new();
    let mut plan = Vec::new();
    for src in order_for(sources, preset) {
        if !seen.insert(src.engine.key()) {
            continue;
        }
        plan.push(CrewChoice {
            engine: src.engine,
            name: src.name,
        });
        if plan.len() == 4 {
            break;
        }
    }
    plan
}

fn ready_for(sources: &[SupplySource], engine: EngineId) -> bool {
    sources
        .iter()
        .any(|s| !s.paid && s.engine == engine && s.state == SupplyState::Ready)
}

/// Move from `current` to the next ready plan member after a limit, picker,
/// session-busy or stopped event. The failed source cools; when no member is
/// ready the result asks for the user and gives the earliest reset time.
pub fn next_crew(
    plan: &[CrewChoice],
    current: &CrewChoice,
    reason: &str,
    sources: &mut [SupplySource],
    now: i64,
    reset_at_ms: Option<i64>,
) -> CrewMove {
    let reason = if reason.trim().is_empty() {
        "limit"
    } else {
        reason.trim()
    };
    let reset = reset_at_ms.unwrap_or(now.saturating_add(DEFAULT_COOL_MS));
    for src in sources.iter_mut() {
        if src.engine == current.engine && !src.paid && src.state == SupplyState::Ready {
            src.state = SupplyState::Cooling;
            src.reset_at = Some(reset);
        }
    }
    let start = plan
        .iter()
        .position(|c| c.engine == current.engine)
        .map(|i| i + 1)
        .unwrap_or(0);
    for offset in 0..plan.len() {
        let choice = &plan[(start + offset) % plan.len()];
        if choice.engine == current.engine || !ready_for(sources, choice.engine) {
            continue;
        }
        return CrewMove {
            next: Some(choice.clone()),
            activity: Some(format!("moved to {} ({reason})", choice.name)),
            needs_you: false,
            waiting_reset_at: None,
        };
    }
    let waiting_reset_at = sources
        .iter()
        .filter(|s| !s.paid && matches!(s.state, SupplyState::Cooling | SupplyState::Limit))
        .filter_map(|s| s.reset_at)
        .min();
    CrewMove {
        next: None,
        activity: None,
        needs_you: true,
        waiting_reset_at,
    }
}

/// Number of different engines among the ready free sources.
pub fn distinct_engines(sources: &[SupplySource]) -> usize {
    use std::collections::BTreeSet;
    free_pool(sources)
        .into_iter()
        .map(|s| s.engine.key())
        .collect::<BTreeSet<_>>()
        .len()
}

/// First ready free source in pool order. A paid row is never picked.
pub fn select_source(sources: &[SupplySource], _now: i64) -> Option<usize> {
    sources
        .iter()
        .position(|s| !s.paid && s.state == SupplyState::Ready)
}

/// Mark the failed source `Cooling` with its reset time and rotate to the next
/// ready free source in the same tick. With nothing ready, return NEEDS YOU
/// with the earliest reset time so the pool can resume by itself.
pub fn advance_after_limit(
    sources: &mut [SupplySource],
    failed: usize,
    now: i64,
    reset_at_ms: Option<i64>,
) -> RotateOutcome {
    if let Some(src) = sources.get_mut(failed) {
        src.state = SupplyState::Cooling;
        src.reset_at = Some(reset_at_ms.unwrap_or(now.saturating_add(DEFAULT_COOL_MS)));
    }
    if let Some(next) = select_source(sources, now) {
        return RotateOutcome {
            next: Some(next),
            activity: Some(ACTIVITY_MOVED.to_string()),
            needs_you: false,
            waiting_reset_at: None,
        };
    }
    let earliest = sources
        .iter()
        .filter(|s| !s.paid && matches!(s.state, SupplyState::Cooling | SupplyState::Limit))
        .filter_map(|s| s.reset_at)
        .min();
    RotateOutcome {
        next: None,
        activity: None,
        needs_you: true,
        waiting_reset_at: earliest,
    }
}

/// Move cooling/limit sources whose reset time has passed back to Ready.
pub fn resume_due(sources: &mut [SupplySource], now: i64) -> Vec<usize> {
    let mut resumed = Vec::new();
    for (i, src) in sources.iter_mut().enumerate() {
        if src.paid || !matches!(src.state, SupplyState::Cooling | SupplyState::Limit) {
            continue;
        }
        if src.reset_at.is_some_and(|t| t <= now) {
            src.state = SupplyState::Ready;
            src.reset_at = None;
            resumed.push(i);
        }
    }
    resumed
}

/// Auto-resume when a free source returns: resume due sources and pick one.
pub fn auto_resume(sources: &mut [SupplySource], now: i64) -> ResumeOutcome {
    let resumed = resume_due(sources, now);
    let next = select_source(sources, now);
    ResumeOutcome { resumed, next }
}

/// One TEAM line with the ready source count, engine count and fallback note.
pub fn pool_line(pool: &[SupplySource]) -> String {
    let ready = free_pool(pool).len();
    let engines = distinct_engines(pool);
    let sources = if ready == 1 { "source" } else { "sources" };
    let engines_word = if engines == 1 { "engine" } else { "engines" };
    if ready >= FREE_POOL_TARGET {
        format!(
            "FREE SUPPLY · {ready} ready {sources} on {engines} {engines_word} · never picks a paid plan"
        )
    } else {
        format!(
            "FREE SUPPLY · {ready} ready {sources} on {engines} {engines_word} · Buffy falls back to Built-in rules and keeps probing · never picks a paid plan"
        )
    }
}

pub fn freebuff_allowed(settings: &Settings) -> bool {
    settings.freebuff_ack && settings.freebuff_automation_ack && settings.auto_model_fallback
}

/// Build the pool from real local facts: uptime statuses plus enabled provider
/// slots. Freebuff joins only with both acks and the auto-fallback switch on;
/// Freebuff Desktop is read-only and never joins.
pub fn pool_from_statuses(statuses: &[EngineStatus], settings: &Settings) -> Vec<SupplySource> {
    let map = |state: EngineState| match state {
        EngineState::Ready => SupplyState::Ready,
        EngineState::Working => SupplyState::Working,
        EngineState::Cooling => SupplyState::Cooling,
        EngineState::Limit => SupplyState::Limit,
        EngineState::Unknown => SupplyState::Unknown,
    };
    let mut out = Vec::new();
    for st in statuses {
        match st.id {
            "freebuff-cli" => {
                if freebuff_allowed(settings) {
                    out.push(SupplySource::new(
                        EngineId::Freebuff,
                        "Freebuff CLI",
                        map(st.state),
                    ));
                }
            }
            "freecode" => out.push(SupplySource::new(
                EngineId::Freecode,
                "freecode",
                map(st.state),
            )),
            "use-pc" => out.push(SupplySource::new(
                EngineId::Hosted,
                "Use this PC",
                map(st.state),
            )),
            _ => {}
        }
    }
    for (i, slot) in settings.provider_slots.iter().enumerate() {
        if !slot.enabled {
            continue;
        }
        if matches!(
            slot.provider,
            ProviderId::FreebuffCli | ProviderId::FreebuffDesktop | ProviderId::Reserved
        ) {
            continue;
        }
        out.push(SupplySource::new(
            EngineId::Provider(i as u8),
            &slot.label,
            SupplyState::Ready,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::providers::{ProviderId, default_slots};
    use crate::uptime::{EngineAction, EngineState, EngineStatus};
    use std::collections::BTreeSet;

    const NOW: i64 = 2_000_000_000_000;

    fn status(
        id: &'static str,
        label: &'static str,
        state: EngineState,
        action: EngineAction,
    ) -> EngineStatus {
        EngineStatus {
            id,
            label,
            state,
            detail: String::new(),
            action,
        }
    }

    fn all_ready_statuses() -> Vec<EngineStatus> {
        vec![
            status(
                "freebuff-cli",
                "Freebuff CLI",
                EngineState::Ready,
                EngineAction::FreebuffCli,
            ),
            status(
                "freecode",
                "freecode",
                EngineState::Ready,
                EngineAction::Freecode,
            ),
            status(
                "use-pc",
                "Use this PC",
                EngineState::Ready,
                EngineAction::UsePc,
            ),
            status(
                "freebuff-desktop",
                "Freebuff Desktop",
                EngineState::Ready,
                EngineAction::None,
            ),
        ]
    }

    fn settings_with_kilo() -> Settings {
        let mut s = Settings::default();
        let mut slots = default_slots();
        for slot in &mut slots {
            if slot.provider == ProviderId::Kilo {
                slot.enabled = true;
            }
        }
        s.provider_slots = slots;
        s
    }

    #[test]
    fn zero_freebuff_pool_has_three_different_engines() {
        let mut s = settings_with_kilo();
        s.freebuff_ack = false;
        let sources = pool_from_statuses(&all_ready_statuses(), &s);
        let pool = free_pool(&sources);
        assert_eq!(pool.len(), FREE_POOL_TARGET, "{pool:?}");
        assert_eq!(distinct_engines(&pool), FREE_POOL_TARGET);
        assert!(
            pool.iter().all(|p| p.engine != EngineId::Freebuff),
            "{pool:?}"
        );
        let engines: BTreeSet<String> = pool.iter().map(|p| p.engine.key()).collect();
        assert!(engines.contains("freecode"), "{engines:?}");
        assert!(engines.contains("hosted"), "{engines:?}");
        assert!(
            engines.iter().any(|e| e.starts_with("provider-")),
            "{engines:?}"
        );
    }

    #[test]
    fn freebuff_is_skipped_until_both_acks_and_the_switch_are_on() {
        let mut s = settings_with_kilo();
        s.freebuff_ack = true;
        s.freebuff_automation_ack = false;
        assert!(!freebuff_allowed(&s));
        let sources = pool_from_statuses(&all_ready_statuses(), &s);
        assert!(sources.iter().all(|p| p.engine != EngineId::Freebuff));
        assert_eq!(select_source(&sources, NOW), Some(0));
        s.freebuff_automation_ack = true;
        assert!(
            !freebuff_allowed(&s),
            "auto_model_fallback switch is still off"
        );
        s.auto_model_fallback = true;
        assert!(freebuff_allowed(&s));
        let sources = pool_from_statuses(&all_ready_statuses(), &s);
        assert_eq!(sources[0].engine, EngineId::Freebuff);
        assert_eq!(select_source(&sources, NOW), Some(0));
    }

    #[test]
    fn limit_moves_to_next_source_in_the_same_tick() {
        let mut sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
        ];
        let out = advance_after_limit(&mut sources, 0, NOW, Some(NOW + 5_000));
        assert_eq!(out.next, Some(1), "{out:?}");
        assert_eq!(out.activity.as_deref(), Some(ACTIVITY_MOVED));
        assert!(!out.needs_you);
        assert_eq!(sources[0].state, SupplyState::Cooling);
        assert_eq!(sources[0].reset_at, Some(NOW + 5_000));
        assert_eq!(select_source(&sources, NOW), Some(1));
        assert_eq!(select_source(&sources, NOW + 1), Some(1));
    }

    #[test]
    fn cooling_sources_are_skipped_until_their_reset_time() {
        let mut sources = vec![
            SupplySource::cooling(EngineId::Freecode, "freecode", NOW + 5_000),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
        ];
        assert_eq!(select_source(&sources, NOW), Some(1));
        assert!(resume_due(&mut sources, NOW + 4_999).is_empty());
        assert_eq!(sources[0].state, SupplyState::Cooling);
        assert_eq!(resume_due(&mut sources, NOW + 5_000), vec![0]);
        assert_eq!(sources[0].state, SupplyState::Ready);
        assert_eq!(sources[0].reset_at, None);
    }

    #[test]
    fn all_out_needs_you_with_earliest_reset_and_auto_resumes() {
        let mut sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
        ];
        let first = advance_after_limit(&mut sources, 0, NOW, Some(NOW + 7_000));
        assert_eq!(first.next, Some(1));
        let out = advance_after_limit(&mut sources, 1, NOW, Some(NOW + 5_000));
        assert_eq!(out.next, None, "{out:?}");
        assert!(out.needs_you);
        assert_eq!(out.waiting_reset_at, Some(NOW + 5_000));
        assert!(out.activity.is_none());
        let early = auto_resume(&mut sources, NOW + 4_999);
        assert!(early.resumed.is_empty(), "{early:?}");
        assert_eq!(early.next, None);
        let due = auto_resume(&mut sources, NOW + 5_000);
        assert_eq!(due.resumed, vec![1], "{due:?}");
        assert_eq!(due.next, Some(1), "{due:?}");
    }

    #[test]
    fn paid_sources_are_never_picked_or_counted() {
        let sources = vec![
            SupplySource::paid(EngineId::Freebuff, "Paid plan"),
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
        ];
        assert_eq!(select_source(&sources, NOW), Some(1));
        let pool = free_pool(&sources);
        assert_eq!(pool.len(), 1);
        assert_eq!(pool[0].name, "freecode");
        let paid_only = vec![SupplySource::paid(EngineId::Freebuff, "Paid plan")];
        assert!(free_pool(&paid_only).is_empty());
        assert_eq!(select_source(&paid_only, NOW), None);
        let out = advance_after_limit(&mut paid_only.clone(), 0, NOW, Some(NOW + 1));
        assert_eq!(out.next, None);
        assert!(out.needs_you);
    }

    #[test]
    fn paid_only_pool_falls_back_to_builtin_rules_line() {
        let sources = vec![SupplySource::paid(EngineId::Freebuff, "Paid plan")];
        let line = pool_line(&sources);
        assert!(line.contains("0 ready source"), "{line}");
        assert!(line.contains("Built-in rules"), "{line}");
        assert!(line.contains("never picks a paid plan"), "{line}");
    }

    #[test]
    fn three_ready_engines_fill_the_pool_line() {
        let sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ];
        let line = pool_line(&sources);
        assert!(line.contains("3 ready source"), "{line}");
        assert!(line.contains("3 engine"), "{line}");
        assert!(line.contains("never picks a paid plan"), "{line}");
    }

    #[test]
    fn paired_pc_leased_source_is_lent_and_can_take_over() {
        let mut sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::leased("PC-B", EngineId::Provider(3), "Kilo Code"),
        ];
        let pool = free_pool(&sources);
        assert_eq!(pool.len(), 2);
        assert_eq!(pool[1].leased_pc.as_deref(), Some("PC-B"));
        assert_eq!(distinct_engines(&pool), 2);
        let line = pool_line(&sources);
        assert!(line.contains("2 ready source"), "{line}");
        assert!(line.contains("2 engine"), "{line}");
        let out = advance_after_limit(&mut sources, 0, NOW, Some(NOW + 1_000));
        assert_eq!(out.next, Some(1), "borrowed idle engine takes over");
        assert_eq!(sources[1].leased_pc.as_deref(), Some("PC-B"));
    }

    #[test]
    fn pool_from_statuses_maps_states_and_enabled_providers() {
        let mut s = settings_with_kilo();
        s.freebuff_ack = false;
        for slot in &mut s.provider_slots {
            if slot.provider == ProviderId::Reserved {
                slot.enabled = true;
            }
        }
        let statuses = vec![
            status(
                "freebuff-cli",
                "Freebuff CLI",
                EngineState::Ready,
                EngineAction::FreebuffCli,
            ),
            status(
                "freecode",
                "freecode",
                EngineState::Limit,
                EngineAction::Freecode,
            ),
            status(
                "use-pc",
                "Use this PC",
                EngineState::Cooling,
                EngineAction::UsePc,
            ),
            status(
                "freebuff-desktop",
                "Freebuff Desktop",
                EngineState::Ready,
                EngineAction::None,
            ),
        ];
        let sources = pool_from_statuses(&statuses, &s);
        assert!(sources.iter().all(|p| p.engine != EngineId::Freebuff));
        assert!(
            sources
                .iter()
                .all(|p| p.engine != EngineId::Hosted || p.state == SupplyState::Cooling)
        );
        let freecode = sources
            .iter()
            .find(|p| p.engine == EngineId::Freecode)
            .unwrap();
        assert_eq!(freecode.state, SupplyState::Limit);
        let ready = free_pool(&sources);
        assert_eq!(ready.len(), 1, "{ready:?}");
        assert!(matches!(ready[0].engine, EngineId::Provider(_)));
        assert_eq!(ready[0].name, "Kilo Code");
        assert!(sources.iter().all(|p| p.name != "Reserved"));
    }

    #[test]
    fn disabled_providers_do_not_join_the_pool() {
        let s = Settings {
            freebuff_ack: false,
            ..Settings::default()
        };
        let statuses = vec![status(
            "freecode",
            "freecode",
            EngineState::Ready,
            EngineAction::Freecode,
        )];
        let sources = pool_from_statuses(&statuses, &s);
        assert_eq!(free_pool(&sources).len(), 1);
        assert!(
            sources
                .iter()
                .all(|p| !matches!(p.engine, EngineId::Provider(_)))
        );
    }

    #[test]
    fn working_and_unknown_sources_are_not_ready() {
        let sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Working),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Unknown),
            SupplySource::new(EngineId::Provider(1), "OpenCode", SupplyState::Off),
            SupplySource::new(EngineId::Provider(2), "Kilo Code", SupplyState::Ready),
        ];
        assert!(free_pool(&sources).len() == 1);
        assert_eq!(select_source(&sources, NOW), Some(3));
        let pool = free_pool(&sources);
        assert_eq!(pool[0].name, "Kilo Code");
    }

    #[test]
    fn engine_keys_are_distinct_for_provider_slots() {
        assert_ne!(EngineId::Provider(1).key(), EngineId::Provider(2).key());
        assert_ne!(EngineId::Freecode.key(), EngineId::Hosted.key());
        assert_ne!(EngineId::Freebuff.key(), EngineId::Freecode.key());
        assert_eq!(SupplyState::Cooling.label(), "cooling");
    }

    fn crew_sources_three() -> Vec<SupplySource> {
        vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ]
    }

    #[test]
    fn order_for_puts_ready_non_freebuff_sources_first() {
        let sources = vec![
            SupplySource::new(EngineId::Freebuff, "Freebuff CLI", SupplyState::Ready),
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::paid(EngineId::Provider(1), "Paid plan"),
            SupplySource::cooling(EngineId::Provider(3), "Kilo Code", NOW + 1000),
        ];
        let ordered = order_for(&sources, "freebuff_center");
        let keys: Vec<String> = ordered.iter().map(|s| s.engine.key()).collect();
        assert_eq!(keys, ["freecode", "hosted", "freebuff"]);
    }

    #[test]
    fn crew_plan_with_no_freebuff_has_three_live_engines() {
        let mut s = settings_with_kilo();
        s.freebuff_ack = false;
        let sources = pool_from_statuses(&all_ready_statuses(), &s);
        let plan = crew_plan("grill", &sources, "freebuff_center", NOW);
        assert_eq!(plan.len(), 3, "{plan:?}");
        let keys: BTreeSet<String> = plan.iter().map(|c| c.engine.key()).collect();
        assert_eq!(keys.len(), 3, "{keys:?}");
        assert!(keys.contains("freecode"));
        assert!(keys.contains("hosted"));
        assert!(keys.iter().any(|k| k.starts_with("provider-")));
        assert!(plan.iter().all(|c| c.engine != EngineId::Freebuff));
    }

    #[test]
    fn crew_plan_four_roles_put_freebuff_last() {
        let sources = vec![
            SupplySource::new(EngineId::Freebuff, "Freebuff CLI", SupplyState::Ready),
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(3), "Kilo Code", SupplyState::Ready),
        ];
        let plan = crew_plan("build", &sources, "freebuff_center", NOW);
        assert_eq!(plan.len(), 4, "{plan:?}");
        let keys: Vec<String> = plan.iter().map(|c| c.engine.key()).collect();
        assert_eq!(keys, ["freecode", "hosted", "provider-3", "freebuff"]);
        assert_eq!(plan[0].name, "freecode");
        assert_eq!(plan[1].name, "Use this PC");
    }

    #[test]
    fn crew_plan_dedups_repeated_engine_and_caps_at_four() {
        let sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode A", SupplyState::Ready),
            SupplySource::new(EngineId::Freecode, "freecode B", SupplyState::Ready),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(1), "OpenCode", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(2), "Kilo Code", SupplyState::Ready),
            SupplySource::new(EngineId::Provider(4), "Antigravity", SupplyState::Ready),
        ];
        let plan = crew_plan("review", &sources, "freebuff_center", NOW);
        assert_eq!(plan.len(), 4, "{plan:?}");
        let keys: BTreeSet<String> = plan.iter().map(|c| c.engine.key()).collect();
        assert_eq!(keys.len(), 4, "{keys:?}");
        assert_eq!(plan[0].name, "freecode A");
    }

    #[test]
    fn crew_plan_with_only_paid_or_unready_sources_is_empty() {
        let sources = vec![
            SupplySource::paid(EngineId::Freebuff, "Paid plan"),
            SupplySource::cooling(EngineId::Freecode, "freecode", NOW + 1),
            SupplySource::new(EngineId::Hosted, "Use this PC", SupplyState::Working),
        ];
        assert!(crew_plan("grill", &sources, "freebuff_center", NOW).is_empty());
    }

    #[test]
    fn next_crew_on_limit_moves_to_companion_and_cools_lead() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        let out = next_crew(
            &plan,
            &plan[0],
            "limit",
            &mut sources,
            NOW,
            Some(NOW + 5_000),
        );
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (limit)")
        );
        assert!(!out.needs_you);
        assert_eq!(sources[0].state, SupplyState::Cooling);
        assert_eq!(sources[0].reset_at, Some(NOW + 5_000));
    }

    #[test]
    fn next_crew_reroutes_picker_session_busy_and_stopped() {
        for reason in ["picker", "session busy", "stopped"] {
            let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
            let mut sources = crew_sources_three();
            let out = next_crew(&plan, &plan[0], reason, &mut sources, NOW, None);
            assert_eq!(out.next, Some(plan[1].clone()), "{reason}: {out:?}");
            assert_eq!(
                out.activity.as_deref(),
                Some(format!("moved to Use this PC ({reason})").as_str())
            );
            assert!(!out.needs_you);
        }
    }

    #[test]
    fn next_crew_skips_plan_member_that_is_not_ready() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        sources[1].state = SupplyState::Limit;
        sources[1].reset_at = Some(NOW + 500);
        let out = next_crew(&plan, &plan[0], "limit", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[2].clone()), "{out:?}");
        assert_eq!(out.activity.as_deref(), Some("moved to Kilo Code (limit)"));
        assert!(!out.needs_you);
    }

    #[test]
    fn next_crew_all_out_needs_you_with_earliest_reset() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        sources[1].state = SupplyState::Cooling;
        sources[1].reset_at = Some(NOW + 2_000);
        sources[2].state = SupplyState::Limit;
        sources[2].reset_at = Some(NOW + 3_000);
        let out = next_crew(
            &plan,
            &plan[0],
            "limit",
            &mut sources,
            NOW,
            Some(NOW + 5_000),
        );
        assert_eq!(out.next, None, "{out:?}");
        assert!(out.activity.is_none());
        assert!(out.needs_you);
        assert_eq!(out.waiting_reset_at, Some(NOW + 2_000));
    }

    #[test]
    fn next_crew_never_picks_a_paid_plan_member() {
        let plan = vec![
            CrewChoice {
                engine: EngineId::Freecode,
                name: "freecode".into(),
            },
            CrewChoice {
                engine: EngineId::Freebuff,
                name: "Paid plan".into(),
            },
        ];
        let mut sources = vec![
            SupplySource::new(EngineId::Freecode, "freecode", SupplyState::Ready),
            SupplySource::paid(EngineId::Freebuff, "Paid plan"),
        ];
        let out = next_crew(&plan, &plan[0], "limit", &mut sources, NOW, None);
        assert_eq!(out.next, None, "{out:?}");
        assert!(out.needs_you);
    }

    #[test]
    fn next_crew_wraps_to_an_earlier_ready_member() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        let out = next_crew(&plan, &plan[2], "session busy", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[0].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to freecode (session busy)")
        );
    }

    #[test]
    fn next_crew_defaults_reason_and_reset_when_missing() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        let out = next_crew(&plan, &plan[0], "", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[1].clone()), "{out:?}");
        assert_eq!(
            out.activity.as_deref(),
            Some("moved to Use this PC (limit)")
        );
        assert_eq!(sources[0].reset_at, Some(NOW + DEFAULT_COOL_MS));
    }

    #[test]
    fn next_crew_with_unknown_current_starts_at_plan_head() {
        let plan = crew_plan("build", &crew_sources_three(), "freebuff_center", NOW);
        let mut sources = crew_sources_three();
        let unknown = CrewChoice {
            engine: EngineId::Provider(99),
            name: "other".into(),
        };
        let out = next_crew(&plan, &unknown, "stopped", &mut sources, NOW, None);
        assert_eq!(out.next, Some(plan[0].clone()), "{out:?}");
        assert_eq!(out.activity.as_deref(), Some("moved to freecode (stopped)"));
    }
}
