//! finish/fixtures: isolated synthetic fixture builders for wave D (D3).
//! Every fixture is deterministic, has no real credentials, no real chat ids
//! and no network access. See docs/finish-fixtures.md for the scenario table.

use super::events::{CoverageQuality, Event, EventKind, SCHEMA_VERSION};
use super::metrics::QuotaSample;

const BASE_MS: i64 = 1_800_000_000_000; // 2027-01-15T08:00:00Z
const MIN: i64 = 60_000;

fn base(origin: &str, sequence: u64, pc: &str, kind: EventKind, occurred_at: i64) -> Event {
    Event {
        schema: SCHEMA_VERSION,
        origin: origin.into(),
        sequence,
        outcome_id: None,
        pc: pc.into(),
        project: None,
        ticket: None,
        run: None,
        attempt: None,
        agent: None,
        kind,
        occurred_at,
        observed_at: occurred_at,
        span_ms: None,
        evidence: None,
        coverage: CoverageQuality::Observed,
        summary: String::new(),
    }
}

/// One work span event on a PC for a project, `minutes` long.
pub fn work(
    pc: &str,
    project: &str,
    start_ms: i64,
    minutes: i64,
    coverage: CoverageQuality,
) -> Event {
    let mut e = base(pc, 1, pc, EventKind::Work, start_ms);
    e.project = Some(project.into());
    e.span_ms = Some(minutes * MIN);
    e.coverage = coverage;
    e.summary = format!("{pc} worked {minutes}m on {project}");
    e
}

/// One accepted outcome event (ticket + revision).
pub fn accepted(
    origin: &str,
    sequence: u64,
    pc: &str,
    occurred_ms: i64,
    outcome_id: &str,
    ticket: &str,
) -> Event {
    let mut e = base(origin, sequence, pc, EventKind::Accepted, occurred_ms);
    e.outcome_id = Some(outcome_id.into());
    e.ticket = Some(ticket.into());
    e.coverage = CoverageQuality::Verified;
    e.summary = format!("accepted {outcome_id}");
    e
}

/// Give every event a unique increasing sequence per origin.
fn renumber(events: &mut [Event]) {
    let mut next: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for ev in events.iter_mut() {
        let n = next.entry(ev.origin.clone()).or_insert(0);
        *n += 1;
        ev.sequence = *n;
    }
}

/// Single-PC night: one PC works two projects and accepts one ticket.
pub fn single_pc() -> Vec<Event> {
    let mut events = vec![
        work("asus", "buffdeck", BASE_MS, 60, CoverageQuality::Verified),
        work(
            "asus",
            "flock",
            BASE_MS + 60 * MIN,
            30,
            CoverageQuality::Verified,
        ),
        accepted("asus", 3, "asus", BASE_MS + 90 * MIN, "t1@r1", "t1"),
    ];
    renumber(&mut events);
    events
}

/// Three-PC night: ASUS, AW and Legion all report work plus one accepted ticket each.
pub fn three_pc() -> Vec<Event> {
    let mut events = vec![
        work("asus", "buffdeck", BASE_MS, 45, CoverageQuality::Verified),
        work(
            "aw",
            "flock",
            BASE_MS + 10 * MIN,
            30,
            CoverageQuality::Verified,
        ),
        work(
            "legion",
            "buffdeck",
            BASE_MS + 20 * MIN,
            25,
            CoverageQuality::Observed,
        ),
        accepted("asus", 2, "asus", BASE_MS + 50 * MIN, "t1@r1", "t1"),
        accepted("aw", 1, "aw", BASE_MS + 40 * MIN, "t2@r1", "t2"),
        accepted("legion", 1, "legion", BASE_MS + 45 * MIN, "t3@r1", "t3"),
    ];
    renumber(&mut events);
    events
}

/// Offline scenario: AW goes offline for 20 minutes inside the window.
pub type OfflineScenario = (Vec<Event>, Vec<(String, (i64, i64))>);

pub fn offline_scenario() -> OfflineScenario {
    let mut events = vec![
        work("asus", "buffdeck", BASE_MS, 60, CoverageQuality::Verified),
        work("aw", "flock", BASE_MS, 10, CoverageQuality::Observed),
    ];
    renumber(&mut events);
    let offline = vec![("aw".to_string(), (BASE_MS + 15 * MIN, BASE_MS + 35 * MIN))];
    (events, offline)
}

/// No-consent scenario: only reported completions, no work evidence at all.
pub fn no_consent_scenario() -> Vec<Event> {
    let mut e = base("asus", 1, "asus", EventKind::Reported, BASE_MS + 5 * MIN);
    e.summary = "reported done, work evidence not collected (no consent)".into();
    vec![e]
}

/// Quota scenario: one valid 3-sample burn and one invalid 2-sample period.
pub fn quota_scenario() -> (Vec<QuotaSample>, Vec<QuotaSample>) {
    let good = vec![
        QuotaSample {
            at_ms: BASE_MS,
            used_units: 10.0,
            allowance_units: Some(150.0),
            period_id: "2027-01-15".into(),
        },
        QuotaSample {
            at_ms: BASE_MS + 60 * MIN,
            used_units: 20.0,
            allowance_units: Some(150.0),
            period_id: "2027-01-15".into(),
        },
        QuotaSample {
            at_ms: BASE_MS + 120 * MIN,
            used_units: 30.0,
            allowance_units: Some(150.0),
            period_id: "2027-01-15".into(),
        },
    ];
    let short = vec![
        QuotaSample {
            at_ms: BASE_MS,
            used_units: 5.0,
            allowance_units: Some(100.0),
            period_id: "2027-01-16".into(),
        },
        QuotaSample {
            at_ms: BASE_MS + 60 * MIN,
            used_units: 15.0,
            allowance_units: Some(100.0),
            period_id: "2027-01-16".into(),
        },
    ];
    (good, short)
}

/// Review mismatch: ticket t9 is accepted and later reported complete twice, then reopened.
pub fn review_mismatch_scenario() -> Vec<Event> {
    let mut reported1 = base("asus", 2, "asus", EventKind::Reported, BASE_MS + 40 * MIN);
    reported1.ticket = Some("t9".into());
    let mut reported2 = base("asus", 3, "asus", EventKind::Reported, BASE_MS + 41 * MIN);
    reported2.ticket = Some("t9".into());
    let mut reopened = base("asus", 4, "asus", EventKind::Reopened, BASE_MS + 42 * MIN);
    reopened.ticket = Some("t9".into());
    let mut events = vec![
        accepted("asus", 1, "asus", BASE_MS + 20 * MIN, "t9@r1", "t9"),
        reported1,
        reported2,
        reopened,
    ];
    renumber(&mut events);
    events
}

/// Localization scenario: CJK, RTL and a very long summary, with control chars.
pub fn localization_scenario() -> Vec<Event> {
    let mut cjk = base("asus", 1, "asus", EventKind::Reported, BASE_MS);
    cjk.summary = "受入テスト 完了".into();
    let mut rtl = base("asus", 2, "asus", EventKind::Reported, BASE_MS + MIN);
    rtl.summary = "تم قبول التسليم".into();
    let mut long = base("asus", 3, "asus", EventKind::Reported, BASE_MS + 2 * MIN);
    long.summary = format!("{}\u{0007}", "x".repeat(260));
    let mut events = vec![cjk, rtl, long];
    renumber(&mut events);
    events
}

/// Replay scenario: every event arrives twice. A mirror copies events verbatim,
/// so `(origin, sequence)` stays the same and replay cannot inflate totals.
pub fn replay_scenario() -> Vec<Event> {
    let events = single_pc();
    let mut out = events.clone();
    out.extend(events);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finish::events::{Journal, RecordOutcome, redact_summary};
    use crate::finish::metrics::{
        Bucket, Filter, coverage, forecast_depletion, outcomes, spans_from_events, trend, work_time,
    };

    const WINDOW: i64 = 120 * MIN;

    #[test]
    fn single_pc_fixture_counts_one_outcome_and_ninety_minutes() {
        let events = single_pc();
        let spans = spans_from_events(&events).unwrap();
        let report = work_time(&spans, BASE_MS, BASE_MS + WINDOW, &Filter::default());
        assert_eq!(report.total_ms, 90 * MIN);
        assert_eq!(
            outcomes(&events, BASE_MS, BASE_MS + WINDOW).accepted_outcomes,
            1
        );
    }

    #[test]
    fn three_pc_fixture_keeps_each_pc_and_project() {
        let events = three_pc();
        let spans = spans_from_events(&events).unwrap();
        let report = work_time(&spans, BASE_MS, BASE_MS + WINDOW, &Filter::default());
        assert_eq!(report.total_ms, 100 * MIN);
        assert_eq!(report.per_pc.len(), 3);
        assert_eq!(
            outcomes(&events, BASE_MS, BASE_MS + WINDOW).accepted_outcomes,
            3
        );
        let bars = trend(&spans, BASE_MS, BASE_MS + WINDOW, Bucket::Hour);
        assert_eq!(bars.iter().map(|b| b.total_ms).sum::<i64>(), 100 * MIN);
    }

    #[test]
    fn offline_fixture_shows_offline_and_unobserved_without_fake_work() {
        let (events, offline) = offline_scenario();
        let known = vec!["asus".to_string(), "aw".to_string()];
        let cov = coverage(&events, (BASE_MS, BASE_MS + WINDOW), &known, &offline);
        let aw = cov.iter().find(|c| c.pc == "aw").unwrap();
        assert_eq!(aw.observed_ms, 10 * MIN);
        assert_eq!(aw.offline_ms, 20 * MIN);
        assert_eq!(aw.unobserved_ms, 90 * MIN);
        let spans = spans_from_events(&events).unwrap();
        let report = work_time(&spans, BASE_MS, BASE_MS + WINDOW, &Filter::default());
        assert_eq!(
            report.total_ms,
            70 * MIN,
            "offline and unobserved time is never work"
        );
    }

    #[test]
    fn no_consent_fixture_reports_no_work_evidence() {
        let events = no_consent_scenario();
        let spans = spans_from_events(&events).unwrap();
        assert!(spans.is_empty());
        let summary = outcomes(&events, BASE_MS, BASE_MS + WINDOW);
        assert_eq!(summary.reported, 1);
        assert_eq!(summary.accepted_outcomes, 0);
        let cov = coverage(
            &events,
            (BASE_MS, BASE_MS + WINDOW),
            &["asus".to_string()],
            &[],
        );
        assert_eq!(cov[0].observed_ms, 0);
        assert_eq!(cov[0].unobserved_ms, WINDOW);
    }

    #[test]
    fn quota_fixture_forecasts_only_the_three_sample_period() {
        let (good, short) = quota_scenario();
        let est = forecast_depletion(&good, BASE_MS + 120 * MIN).unwrap();
        assert_eq!(est.samples, 3);
        assert!((est.rate_units_per_hour - 10.0).abs() < 1e-9);
        assert!((est.hours_left - 12.0).abs() < 1e-9);
        assert!(forecast_depletion(&short, BASE_MS + 120 * MIN).is_none());
    }

    #[test]
    fn review_mismatch_fixture_shows_double_report_and_reopen() {
        let events = review_mismatch_scenario();
        let summary = outcomes(&events, BASE_MS, BASE_MS + WINDOW);
        assert_eq!(summary.accepted_outcomes, 1);
        assert_eq!(summary.reported, 2);
        assert_eq!(summary.reopened, 1);
    }

    #[test]
    fn localization_fixture_redacts_and_caps_without_losing_scripts() {
        let events = localization_scenario();
        let texts: Vec<String> = events.iter().map(|e| redact_summary(&e.summary)).collect();
        assert_eq!(texts[0], "受入テスト 完了");
        assert_eq!(texts[1], "تم قبول التسليم");
        assert!(texts[2].chars().count() <= 200);
        assert!(!texts[2].contains('\u{0007}'));
    }

    #[test]
    fn replay_fixture_does_not_inflate_journal_or_totals() {
        let events = replay_scenario();
        let mut journal = Journal::open_in_memory().unwrap();
        let mut stored = 0;
        let mut duplicates = 0;
        for ev in &events {
            match journal.record(ev, None).unwrap() {
                RecordOutcome::Stored => stored += 1,
                RecordOutcome::Duplicate | RecordOutcome::DuplicateOutcome => duplicates += 1,
            }
        }
        assert_eq!(stored, 3);
        assert_eq!(duplicates, 3);
        let unique = journal.events();
        let spans = spans_from_events(&unique).unwrap();
        let report = work_time(&spans, BASE_MS, BASE_MS + WINDOW, &Filter::default());
        assert_eq!(
            report.total_ms,
            90 * MIN,
            "replay must not inflate work time"
        );
        assert_eq!(
            outcomes(&unique, BASE_MS, BASE_MS + WINDOW).accepted_outcomes,
            1
        );
        assert!(journal.gaps().is_empty());
        assert!(journal.skewed().is_empty());
    }
}
