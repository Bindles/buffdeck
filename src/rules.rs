//! Rules: run an action when a tab goes idle, ends, or on a daily schedule.
//!
//! Rules are stored in `<buffdeck_home>/rules.json`. This module owns the rule
//! data, the store, and the trigger/cooldown/cap logic so the app tick only calls
//! [`evaluate`] and runs the action on `Ok(())`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DEFAULT_COOLDOWN_SECS: u64 = 300;
pub const MAX_RUNS_PER_DAY: u32 = 20;
pub const DAILY_GRACE_SECS: u64 = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    TabIdle { slot: usize },
    TabEnded { slot: usize },
    Daily { hh: u8, mm: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleAction {
    SendMessage {
        text: String,
    },
    SendTemplate {
        name: String,
        #[serde(default)]
        values: BTreeMap<String, String>,
    },
    StartSession,
}

fn default_cooldown() -> u64 {
    DEFAULT_COOLDOWN_SECS
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub trigger: Trigger,
    pub target: String,
    pub action: RuleAction,
    #[serde(default = "default_cooldown")]
    pub cooldown_secs: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub last_run_ms: i64,
    #[serde(default)]
    pub runs_today: u32,
    /// Local date (`YYYY-MM-DD`) that `runs_today` belongs to.
    #[serde(default)]
    pub runs_day: String,
}

/// An event the tick sends to every rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    TabIdle(usize),
    TabEnded(usize),
    Tick(chrono::NaiveDateTime),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Disabled,
    WrongTrigger,
    NotTime,
    AlreadyRanToday,
    TargetWorking,
    Cooldown,
    DailyCap,
}

impl Refusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Refusal::Disabled => "rule is disabled",
            Refusal::WrongTrigger => "trigger does not match this event",
            Refusal::NotTime => "not at the rule time",
            Refusal::AlreadyRanToday => "rule already ran today",
            Refusal::TargetWorking => "target is working",
            Refusal::Cooldown => "rule is in cooldown",
            Refusal::DailyCap => "rule reached the daily cap",
        }
    }
}

pub fn rules_path() -> PathBuf {
    crate::config::buffdeck_home().join("rules.json")
}

pub fn load_from(path: &Path) -> Vec<Rule> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<Rule>>(&text).unwrap_or_default()
}

pub fn save_to(path: &Path, rules: &[Rule]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(rules).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn load() -> Vec<Rule> {
    load_from(&rules_path())
}

pub fn save(rules: &[Rule]) -> Result<(), String> {
    save_to(&rules_path(), rules)
}

pub fn new_rule_id(now_ms: i64, n: u32) -> String {
    format!("rule-{}-{}", now_ms, n)
}

pub fn validate_name(name: &str) -> Result<(), String> {
    let t = name.trim();
    if t.is_empty() {
        return Err("rule name is empty".to_string());
    }
    if t.chars().count() > 80 {
        return Err("rule name is too long (80 characters at most)".to_string());
    }
    if t.chars().any(|c| c.is_control()) {
        return Err("rule name has control characters".to_string());
    }
    Ok(())
}

fn day_string(dt: chrono::NaiveDateTime) -> String {
    dt.format("%Y-%m-%d").to_string()
}

/// Check one rule against one event and update its run counters on success.
///
/// The rule is not changed when the result is an `Err`. A rule that would fire is
/// refused when its target is working, except for the `tab ended` trigger.
pub fn evaluate(
    rule: &mut Rule,
    event: &Event,
    target_working: bool,
    now_ms: i64,
    now_local: chrono::NaiveDateTime,
) -> Result<(), Refusal> {
    if !rule.enabled {
        return Err(Refusal::Disabled);
    }
    let today = day_string(now_local);
    let runs_today = if rule.runs_day == today {
        rule.runs_today
    } else {
        0
    };

    // 1. Trigger match.
    let is_tab_ended = match (&rule.trigger, event) {
        (Trigger::TabIdle { slot }, Event::TabIdle(s)) => {
            if slot != s {
                return Err(Refusal::WrongTrigger);
            }
            false
        }
        (Trigger::TabEnded { slot }, Event::TabEnded(s)) => {
            if slot != s {
                return Err(Refusal::WrongTrigger);
            }
            true
        }
        (Trigger::Daily { hh, mm }, Event::Tick(now)) => {
            let Some(sched) = now.date().and_hms_opt(*hh as u32, *mm as u32, 0) else {
                return Err(Refusal::NotTime);
            };
            let delta = (*now - sched).num_seconds();
            if !(0..DAILY_GRACE_SECS as i64).contains(&delta) {
                return Err(Refusal::NotTime);
            }
            if rule.runs_day == today && rule.runs_today > 0 {
                return Err(Refusal::AlreadyRanToday);
            }
            false
        }
        (Trigger::Daily { .. }, _)
        | (Trigger::TabIdle { .. }, _)
        | (Trigger::TabEnded { .. }, _) => {
            return Err(Refusal::WrongTrigger);
        }
    };

    // 2. Never fire into a working target, except on `tab ended`.
    if target_working && !is_tab_ended {
        return Err(Refusal::TargetWorking);
    }

    // 3. Cooldown.
    if rule.last_run_ms > 0
        && now_ms.saturating_sub(rule.last_run_ms) < rule.cooldown_secs.saturating_mul(1000) as i64
    {
        return Err(Refusal::Cooldown);
    }

    // 4. Daily cap.
    if runs_today >= MAX_RUNS_PER_DAY {
        return Err(Refusal::DailyCap);
    }

    // Fire: update the counters.
    rule.runs_day = today;
    rule.runs_today = runs_today + 1;
    rule.last_run_ms = now_ms;
    Ok(())
}

/// One-line description for the message log and toasts.
pub fn fire_label(rule: &Rule) -> String {
    let action = match &rule.action {
        RuleAction::SendMessage { text } => {
            let preview: String = text.chars().take(40).collect();
            format!("send \"{}\"", preview.replace('\n', " "))
        }
        RuleAction::SendTemplate { name, .. } => format!("send template {}", name),
        RuleAction::StartSession => "start session".to_string(),
    };
    format!("rule \"{}\": {} -> {}", rule.name, action, rule.target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn local(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, s)
            .unwrap()
    }

    fn rule(trigger: Trigger) -> Rule {
        Rule {
            id: "r1".into(),
            name: "Test rule".into(),
            trigger,
            target: "a4".into(),
            action: RuleAction::SendMessage { text: "go".into() },
            cooldown_secs: DEFAULT_COOLDOWN_SECS,
            enabled: true,
            last_run_ms: 0,
            runs_today: 0,
            runs_day: String::new(),
        }
    }

    #[test]
    fn tab_idle_matches_only_its_slot() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut r = rule(Trigger::TabIdle { slot: 2 });
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(1), false, 1_000, now),
            Err(Refusal::WrongTrigger)
        );
        assert_eq!(r.runs_today, 0);
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(2), false, 1_000, now),
            Ok(())
        );
        assert_eq!(r.runs_today, 1);
        assert_eq!(r.runs_day, "2026-12-17");
        assert_eq!(r.last_run_ms, 1_000);
        assert_eq!(
            evaluate(&mut r, &Event::TabEnded(2), false, 999_000, now),
            Err(Refusal::WrongTrigger)
        );
    }

    #[test]
    fn tab_ended_fires_for_its_slot() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut r = rule(Trigger::TabEnded { slot: 0 });
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 1_000, now),
            Err(Refusal::WrongTrigger)
        );
        assert_eq!(
            evaluate(&mut r, &Event::TabEnded(0), false, 1_000, now),
            Ok(())
        );
        assert_eq!(r.runs_today, 1);
    }

    #[test]
    fn cooldown_blocks_until_the_window_passes() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut r = rule(Trigger::TabIdle { slot: 0 });
        r.cooldown_secs = 10;
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 1_000, now),
            Ok(())
        );
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 2_000, now),
            Err(Refusal::Cooldown)
        );
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 10_999, now),
            Err(Refusal::Cooldown)
        );
        // 10 seconds after the last run the rule may fire again.
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 11_000, now),
            Ok(())
        );
        assert_eq!(r.runs_today, 2);
    }

    #[test]
    fn daily_cap_stops_at_twenty_runs() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut r = rule(Trigger::TabIdle { slot: 0 });
        r.cooldown_secs = 0;
        for i in 0..MAX_RUNS_PER_DAY {
            assert_eq!(
                evaluate(&mut r, &Event::TabIdle(0), false, 1_000 + i as i64, now),
                Ok(())
            );
        }
        assert_eq!(r.runs_today, MAX_RUNS_PER_DAY);
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 99_000, now),
            Err(Refusal::DailyCap)
        );
        assert_eq!(r.runs_today, MAX_RUNS_PER_DAY);
    }

    #[test]
    fn target_working_refuses_except_for_tab_ended() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut idle = rule(Trigger::TabIdle { slot: 0 });
        assert_eq!(
            evaluate(&mut idle, &Event::TabIdle(0), true, 1_000, now),
            Err(Refusal::TargetWorking)
        );
        assert_eq!(idle.runs_today, 0);

        let mut ended = rule(Trigger::TabEnded { slot: 0 });
        assert_eq!(
            evaluate(&mut ended, &Event::TabEnded(0), true, 1_000, now),
            Ok(())
        );
        assert_eq!(ended.runs_today, 1);
    }

    #[test]
    fn daily_fires_once_in_its_minute_and_not_after() {
        let mut r = rule(Trigger::Daily { hh: 9, mm: 30 });
        r.cooldown_secs = 0;
        // Before the time.
        assert_eq!(
            evaluate(
                &mut r,
                &Event::Tick(local(2026, 12, 17, 9, 29, 59)),
                false,
                1_000,
                local(2026, 12, 17, 9, 29, 59)
            ),
            Err(Refusal::NotTime)
        );
        // At the time: fires.
        let at = local(2026, 12, 17, 9, 30, 0);
        assert_eq!(evaluate(&mut r, &Event::Tick(at), false, 1_000, at), Ok(()));
        // A second tick in the same minute: already ran today.
        let at2 = local(2026, 12, 17, 9, 30, 20);
        assert_eq!(
            evaluate(&mut r, &Event::Tick(at2), false, 2_000, at2),
            Err(Refusal::AlreadyRanToday)
        );
        // After the grace window: not this rule's time any more.
        let late = local(2026, 12, 17, 9, 31, 0);
        assert_eq!(
            evaluate(&mut r, &Event::Tick(late), false, 3_000, late),
            Err(Refusal::NotTime)
        );
        assert_eq!(r.runs_today, 1);
    }

    #[test]
    fn missed_daily_time_does_not_fire_later() {
        let mut r = rule(Trigger::Daily { hh: 9, mm: 30 });
        r.cooldown_secs = 0;
        // BuffDeck starts at 11:00: the 9:30 rule does not fire in a burst.
        let later = local(2026, 12, 17, 11, 0, 0);
        assert_eq!(
            evaluate(&mut r, &Event::Tick(later), false, 1_000, later),
            Err(Refusal::NotTime)
        );
        assert_eq!(r.runs_today, 0);
        // Next day at 9:30 it fires again.
        let next = local(2026, 12, 18, 9, 30, 5);
        assert_eq!(
            evaluate(&mut r, &Event::Tick(next), false, 2_000, next),
            Ok(())
        );
        assert_eq!(r.runs_today, 1);
        assert_eq!(r.runs_day, "2026-12-18");
    }

    #[test]
    fn day_rollover_resets_runs_today() {
        let mut r = rule(Trigger::TabIdle { slot: 0 });
        r.cooldown_secs = 0;
        r.runs_today = MAX_RUNS_PER_DAY;
        r.runs_day = "2026-12-16".into();
        let now = local(2026, 12, 17, 0, 0, 1);
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 1_000, now),
            Ok(())
        );
        assert_eq!(r.runs_day, "2026-12-17");
        assert_eq!(r.runs_today, 1);
    }

    #[test]
    fn disabled_rule_does_not_fire_or_change() {
        let now = local(2026, 12, 17, 10, 0, 0);
        let mut r = rule(Trigger::TabIdle { slot: 0 });
        r.enabled = false;
        assert_eq!(
            evaluate(&mut r, &Event::TabIdle(0), false, 1_000, now),
            Err(Refusal::Disabled)
        );
        assert_eq!(r.last_run_ms, 0);
        assert_eq!(r.runs_today, 0);
    }

    #[test]
    fn store_roundtrip_and_corrupt_load() {
        let dir = std::env::temp_dir().join(format!("bd_rules_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("rules.json");
        assert!(load_from(&path).is_empty());
        let mut r = rule(Trigger::Daily { hh: 9, mm: 30 });
        r.name = "Morning triage".into();
        r.action = RuleAction::SendTemplate {
            name: "triage".into(),
            values: BTreeMap::from([("project".to_string(), "Work".to_string())]),
        };
        save_to(&path, &[r.clone()]).unwrap();
        assert_eq!(load_from(&path), vec![r.clone()]);
        std::fs::write(&path, "not json").unwrap();
        assert!(load_from(&path).is_empty());
        // Serde defaults fill missing optional fields.
        let minimal = r#"{"id":"x","name":"n","trigger":{"type":"tab_idle","slot":1},"target":"a2","action":{"type":"start_session"}}"#;
        let parsed: Rule = serde_json::from_str(minimal).unwrap();
        assert_eq!(parsed.cooldown_secs, DEFAULT_COOLDOWN_SECS);
        assert!(parsed.enabled);
        assert_eq!(parsed.runs_today, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_ids_and_labels() {
        assert!(validate_name("").is_err());
        assert!(validate_name("   ").is_err());
        assert!(validate_name("Daily triage").is_ok());
        assert!(validate_name(&"x".repeat(81)).is_err());
        assert_eq!(new_rule_id(1234, 2), "rule-1234-2");
        let mut r = rule(Trigger::TabIdle { slot: 0 });
        r.name = "Handoff".into();
        assert_eq!(fire_label(&r), "rule \"Handoff\": send \"go\" -> a4");
        r.action = RuleAction::StartSession;
        assert_eq!(fire_label(&r), "rule \"Handoff\": start session -> a4");
    }
}
