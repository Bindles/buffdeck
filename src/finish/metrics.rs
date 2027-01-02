//! finish/metrics: pure interval, work-time, trend, quota forecast and review
//! cursor calculations for BUFFDECK-FINISH §5. No UI, no file writes, no model
//! calls. All times are UTC milliseconds since the epoch, so a DST change only
//! moves the wall clock; elapsed minutes stay exact.

use crate::finish::events::{CoverageQuality, DAY_MS, Event, EventKind};
use std::collections::{BTreeMap, BTreeSet};

pub const HOUR_MS: i64 = 3_600_000;
pub const MINUTE_MS: i64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetricsError {
    /// A `work` event without a span is not usable as an interval.
    MissingSpan,
    /// Negative spans are refused, never clamped to zero.
    NegativeSpan { pc: String, span_ms: i64 },
}

impl std::fmt::Display for MetricsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingSpan => write!(f, "a work event has no span"),
            Self::NegativeSpan { pc, span_ms } => {
                write!(f, "negative span refused on {pc} ({span_ms} ms)")
            }
        }
    }
}

impl std::error::Error for MetricsError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub pc: String,
    pub project: Option<String>,
    pub agent: Option<String>,
    pub start: i64,
    pub end: i64,
}

impl Span {
    pub fn minutes(&self) -> f64 {
        (self.end - self.start) as f64 / MINUTE_MS as f64
    }
}

/// Turn `work` events into spans. A negative span is an error, never zero.
pub fn spans_from_events(events: &[Event]) -> Result<Vec<Span>, MetricsError> {
    let mut out = Vec::new();
    for ev in events {
        if ev.kind != EventKind::Work {
            continue;
        }
        let span_ms = ev.span_ms.ok_or(MetricsError::MissingSpan)?;
        if span_ms < 0 {
            return Err(MetricsError::NegativeSpan {
                pc: ev.pc.clone(),
                span_ms,
            });
        }
        if span_ms == 0 {
            continue;
        }
        out.push(Span {
            pc: ev.pc.clone(),
            project: ev.project.clone(),
            agent: ev.agent.clone(),
            start: ev.occurred_at,
            end: ev.occurred_at + span_ms,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub pc: Option<String>,
    pub project: Option<String>,
    pub agent: Option<String>,
}

impl Span {
    fn matches(&self, filter: &Filter) -> bool {
        filter.pc.as_ref().is_none_or(|v| &self.pc == v)
            && filter
                .project
                .as_ref()
                .is_none_or(|v| self.project.as_deref() == Some(v.as_str()))
            && filter
                .agent
                .as_ref()
                .is_none_or(|v| self.agent.as_deref() == Some(v.as_str()))
    }
}

/// Clip spans to `[from, to)`. Spans ending at or before `from` (or starting at
/// or after `to`) drop out.
pub fn clip(spans: &[Span], from: i64, to: i64) -> Vec<Span> {
    let mut out = Vec::new();
    for span in spans {
        let start = span.start.max(from);
        let end = span.end.min(to);
        if end > start {
            out.push(Span {
                start,
                end,
                ..span.clone()
            });
        }
    }
    out
}

fn union_len(mut intervals: Vec<(i64, i64)>) -> i64 {
    intervals.sort_unstable();
    let mut total = 0i64;
    let mut cur: Option<(i64, i64)> = None;
    for (start, end) in intervals {
        match cur {
            Some((s, e)) if start <= e => cur = Some((s, e.max(end))),
            Some((s, e)) => {
                total += e - s;
                cur = Some((start, end));
            }
            None => cur = Some((start, end)),
        }
    }
    if let Some((s, e)) = cur {
        total += e - s;
    }
    total
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkTimeReport {
    pub window: (i64, i64),
    /// Sum of per-PC interval unions: covered active PC-minutes.
    pub total_ms: i64,
    pub per_pc: Vec<(String, i64)>,
    /// Attributed work time per project; parallel intervals on one PC split
    /// evenly across the distinct active projects.
    pub per_project: Vec<(String, i64)>,
    /// Unknown project slice, preserved so the total adds up.
    pub unassigned_ms: i64,
    pub per_agent: Vec<(String, i64)>,
}

/// Covered active PC-minutes in `[from, to)`: interval union per PC. Overlapping
/// runs on one PC count once. Parallel intervals on one PC are split evenly
/// across the distinct active projects (and agents), and the rest stays in
/// `unassigned_ms`.
pub fn work_time(spans: &[Span], from: i64, to: i64, filter: &Filter) -> WorkTimeReport {
    let filtered: Vec<Span> = spans
        .iter()
        .filter(|s| s.matches(filter))
        .cloned()
        .collect();
    let clipped = clip(&filtered, from, to);
    let mut by_pc: BTreeMap<String, Vec<Span>> = BTreeMap::new();
    for span in clipped {
        by_pc.entry(span.pc.clone()).or_default().push(span);
    }
    let mut report = WorkTimeReport {
        window: (from, to),
        total_ms: 0,
        per_pc: Vec::new(),
        per_project: Vec::new(),
        unassigned_ms: 0,
        per_agent: Vec::new(),
    };
    let mut project_ms: BTreeMap<String, i64> = BTreeMap::new();
    let mut agent_ms: BTreeMap<String, i64> = BTreeMap::new();
    for (pc, pc_spans) in by_pc {
        let union = union_len(pc_spans.iter().map(|s| (s.start, s.end)).collect());
        report.total_ms += union;
        report.per_pc.push((pc, union));
        // Boundaries of this PC's spans give atomic segments.
        let mut bounds: BTreeSet<i64> = BTreeSet::new();
        for s in &pc_spans {
            bounds.insert(s.start);
            bounds.insert(s.end);
        }
        let points: Vec<i64> = bounds.into_iter().collect();
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b <= a {
                continue;
            }
            let active: Vec<&Span> = pc_spans
                .iter()
                .filter(|s| s.start <= a && s.end >= b)
                .collect();
            if active.is_empty() {
                continue;
            }
            let d = b - a;
            let project_set: BTreeSet<&str> =
                active.iter().filter_map(|s| s.project.as_deref()).collect();
            if project_set.is_empty() {
                report.unassigned_ms += d;
            } else {
                split_evenly(d, project_set.into_iter(), &mut project_ms);
            }
            let agent_set: BTreeSet<&str> =
                active.iter().filter_map(|s| s.agent.as_deref()).collect();
            if !agent_set.is_empty() {
                split_evenly(d, agent_set.into_iter(), &mut agent_ms);
            }
        }
    }
    report.per_project = project_ms.into_iter().collect();
    report.per_agent = agent_ms.into_iter().collect();
    report
}

fn split_evenly<'a>(d: i64, keys: impl Iterator<Item = &'a str>, out: &mut BTreeMap<String, i64>) {
    let keys: Vec<&str> = keys.collect();
    let k = keys.len() as i64;
    if k == 0 {
        return;
    }
    let base = d / k;
    let mut rem = d % k;
    for key in keys {
        let mut share = base;
        if rem > 0 {
            share += 1;
            rem -= 1;
        }
        *out.entry(key.to_string()).or_insert(0) += share;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutcomeSummary {
    /// Headline: distinct tickets with an accepted revision in the window; an
    /// outcome without a ticket counts by its stable `outcome_id`.
    pub accepted_outcomes: usize,
    /// Distinct accepted revision ids (superseded revisions roll into one ticket).
    pub accepted_revisions: usize,
    pub reported: usize,
    pub reopened: usize,
    pub failed: usize,
    pub reverted: usize,
}

/// Outcome counts inside `[from, to)` by occurrence time. Duplicate copies of
/// one accepted revision count once; superseded revisions of one ticket roll
/// into one headline outcome.
pub fn outcomes(events: &[Event], from: i64, to: i64) -> OutcomeSummary {
    let mut summary = OutcomeSummary::default();
    let mut groups: BTreeSet<String> = BTreeSet::new();
    let mut revisions: BTreeSet<String> = BTreeSet::new();
    for ev in events {
        if ev.occurred_at < from || ev.occurred_at >= to {
            continue;
        }
        match ev.kind {
            EventKind::Accepted => {
                let revision = ev
                    .outcome_id
                    .clone()
                    .unwrap_or_else(|| format!("{}#{}", ev.origin, ev.sequence));
                let group = ev.ticket.clone().unwrap_or_else(|| revision.clone());
                groups.insert(group);
                revisions.insert(revision);
            }
            EventKind::Reported => summary.reported += 1,
            EventKind::Reopened => summary.reopened += 1,
            EventKind::Failed => summary.failed += 1,
            EventKind::Reverted => summary.reverted += 1,
            _ => {}
        }
    }
    summary.accepted_outcomes = groups.len();
    summary.accepted_revisions = revisions.len();
    summary
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Hour,
    Day,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrendBar {
    pub start: i64,
    pub end: i64,
    pub total_ms: i64,
    pub per_pc: Vec<(String, i64)>,
}

/// Stacked bars for the window. Buckets align to UTC hour or UTC day
/// boundaries; a span crossing midnight contributes to both days.
pub fn trend(spans: &[Span], from: i64, to: i64, bucket: Bucket) -> Vec<TrendBar> {
    let step = match bucket {
        Bucket::Hour => HOUR_MS,
        Bucket::Day => DAY_MS,
    };
    if to <= from {
        return Vec::new();
    }
    let first = from.div_euclid(step) * step;
    let mut bars = Vec::new();
    let mut start = first;
    while start < to {
        let end = (start + step).min(to);
        let clipped = clip(spans, start.max(from), end);
        let mut by_pc: BTreeMap<String, Vec<(i64, i64)>> = BTreeMap::new();
        for s in &clipped {
            by_pc
                .entry(s.pc.clone())
                .or_default()
                .push((s.start, s.end));
        }
        let per_pc: Vec<(String, i64)> = by_pc
            .into_iter()
            .map(|(pc, iv)| (pc, union_len(iv)))
            .filter(|(_, ms)| *ms > 0)
            .collect();
        let total_ms: i64 = per_pc.iter().map(|(_, ms)| *ms).sum();
        bars.push(TrendBar {
            start,
            end,
            total_ms,
            per_pc,
        });
        start += step;
    }
    bars
}

pub fn previous_window(from: i64, to: i64) -> (i64, i64) {
    let len = (to - from).max(0);
    (from - len, from)
}

/// No percent delta from zero or missing history.
pub fn percent_delta(previous: i64, current: i64) -> Option<f64> {
    if previous <= 0 {
        return None;
    }
    Some((current - previous) as f64 * 100.0 / previous as f64)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcCoverage {
    pub pc: String,
    pub verified_ms: i64,
    /// Union of all observed work spans (verified included).
    pub observed_ms: i64,
    pub unobserved_ms: i64,
    pub offline_ms: i64,
    /// A PC with no events at all: missing history stays unknown, never zero work.
    pub unknown_ms: i64,
}

/// Per-PC coverage over the window. Unobserved time is never counted as work,
/// and a known PC with no events at all reports `unknown_ms`, not zeros for
/// work.
pub fn coverage(
    events: &[Event],
    window: (i64, i64),
    known_pcs: &[String],
    offline: &[(String, (i64, i64))],
) -> Vec<PcCoverage> {
    let (from, to) = window;
    let len = (to - from).max(0);
    let mut out = Vec::new();
    for pc in known_pcs {
        let pc_events: Vec<&Event> = events.iter().filter(|e| &e.pc == pc).collect();
        if pc_events.is_empty() {
            out.push(PcCoverage {
                pc: pc.clone(),
                verified_ms: 0,
                observed_ms: 0,
                unobserved_ms: 0,
                offline_ms: 0,
                unknown_ms: len,
            });
            continue;
        }
        let mut observed: Vec<(i64, i64)> = Vec::new();
        let mut verified: Vec<(i64, i64)> = Vec::new();
        for ev in pc_events {
            if ev.kind == EventKind::Work {
                let Some(span) = ev.span_ms.filter(|s| *s > 0) else {
                    continue;
                };
                let start = ev.occurred_at.max(from);
                let end = (ev.occurred_at + span).min(to);
                if end > start {
                    observed.push((start, end));
                    if ev.coverage == CoverageQuality::Verified {
                        verified.push((start, end));
                    }
                }
            }
        }
        let observed_ms = union_len(observed);
        let verified_ms = union_len(verified);
        let offline_iv: Vec<(i64, i64)> = offline
            .iter()
            .filter(|(p, _)| p == pc)
            .map(|(_, (s, e))| ((*s).max(from), (*e).min(to)))
            .filter(|(s, e)| e > s)
            .collect();
        let offline_ms = union_len(offline_iv);
        let unobserved_ms = (len - observed_ms - offline_ms).max(0);
        out.push(PcCoverage {
            pc: pc.clone(),
            verified_ms,
            observed_ms,
            unobserved_ms,
            offline_ms,
            unknown_ms: 0,
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct QuotaSample {
    pub at_ms: i64,
    pub used_units: f64,
    pub allowance_units: Option<f64>,
    pub period_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DepletionEstimate {
    pub rate_units_per_hour: f64,
    pub hours_left: f64,
    pub samples: usize,
    pub label: &'static str,
}

/// Estimate depletion only with at least three comparable measured samples
/// inside one allowance period, positive burn and known units. Anything else
/// hides the forecast (`None`).
pub fn forecast_depletion(samples: &[QuotaSample], now_ms: i64) -> Option<DepletionEstimate> {
    let latest_period = samples.iter().max_by_key(|s| s.at_ms)?.period_id.clone();
    let mut period: Vec<&QuotaSample> = samples
        .iter()
        .filter(|s| s.period_id == latest_period && s.at_ms <= now_ms)
        .collect();
    period.sort_by_key(|s| s.at_ms);
    period.dedup_by_key(|s| s.at_ms);
    if period.len() < 3 {
        return None;
    }
    let first = *period.first()?;
    let last = *period.last()?;
    let allowance = last.allowance_units?;
    if !allowance.is_finite() || allowance <= 0.0 {
        return None;
    }
    let hours = (last.at_ms - first.at_ms) as f64 / HOUR_MS as f64;
    if hours <= 0.0 {
        return None;
    }
    let burn = last.used_units - first.used_units;
    if !burn.is_finite() || burn <= 0.0 {
        return None;
    }
    let rate = burn / hours;
    let left_units = allowance - last.used_units;
    if left_units <= 0.0 {
        return None;
    }
    Some(DepletionEstimate {
        rate_units_per_hour: rate,
        hours_left: left_units / rate,
        samples: period.len(),
        label: "estimate",
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewWindow {
    pub from: i64,
    pub to: i64,
    pub first_review: bool,
}

/// Cursor from the last review time to now. No earlier review means the whole
/// known window up to now.
pub fn since_last_review(last_review_ms: Option<i64>, now_ms: i64) -> ReviewWindow {
    match last_review_ms {
        Some(at) if at < now_ms => ReviewWindow {
            from: at,
            to: now_ms,
            first_review: false,
        },
        Some(_) => ReviewWindow {
            from: now_ms,
            to: now_ms,
            first_review: false,
        },
        None => ReviewWindow {
            from: 0,
            to: now_ms,
            first_review: true,
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewReport {
    pub window: ReviewWindow,
    pub outcomes: OutcomeSummary,
    pub work: WorkTimeReport,
}

pub fn review_report(
    events: &[Event],
    spans: &[Span],
    last_review_ms: Option<i64>,
    now_ms: i64,
) -> ReviewReport {
    let window = since_last_review(last_review_ms, now_ms);
    ReviewReport {
        outcomes: outcomes(events, window.from, window.to),
        work: work_time(spans, window.from, window.to, &Filter::default()),
        window,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finish::fixtures as fx;
    use chrono::DateTime;

    fn ms(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn worked_example_from_section_five() {
        // A runs 01:00-01:40 on P1 and 01:20-02:00 on P2. B works 01:10-01:30.
        let day = ms("2027-01-02T00:00:00Z");
        let at = |h: i64, m: i64| day + h * HOUR_MS + m * MINUTE_MS;
        let events = vec![
            fx::work("A", "P1", at(1, 0), 40, CoverageQuality::Verified),
            fx::work("A", "P2", at(1, 20), 40, CoverageQuality::Verified),
            fx::work("B", "P1", at(1, 10), 20, CoverageQuality::Verified),
        ];
        let spans = spans_from_events(&events).unwrap();
        let report = work_time(&spans, at(1, 0), at(2, 0), &Filter::default());
        assert_eq!(report.total_ms, 80 * MINUTE_MS, "total 80 PC-minutes");
        let pc: BTreeMap<_, _> = report.per_pc.iter().cloned().collect();
        assert_eq!(pc["A"], 60 * MINUTE_MS);
        assert_eq!(pc["B"], 20 * MINUTE_MS);
        let project: BTreeMap<_, _> = report.per_project.iter().cloned().collect();
        assert_eq!(project["P1"], 50 * MINUTE_MS, "A 30 + B 20");
        assert_eq!(project["P2"], 30 * MINUTE_MS, "A 30");
        assert_eq!(report.unassigned_ms, 0);
        // B's missing time stays unobserved (unknown), never zero work.
        let cov = coverage(
            &events,
            (at(1, 0), at(2, 0)),
            &["A".into(), "B".into()],
            &[],
        );
        let b = cov.iter().find(|c| c.pc == "B").unwrap();
        assert_eq!(b.observed_ms, 20 * MINUTE_MS);
        assert_eq!(b.unobserved_ms, 40 * MINUTE_MS);
        assert_eq!(b.unknown_ms, 0);
        // A source with no events at all is unknown, not zeros for work.
        let cov = coverage(&events, (at(1, 0), at(2, 0)), &["C".into()], &[]);
        assert_eq!(cov[0].unknown_ms, 60 * MINUTE_MS);
        assert_eq!(cov[0].observed_ms, 0);
    }

    #[test]
    fn parallel_projects_and_unassigned_preserve_the_total() {
        let day = ms("2027-01-02T00:00:00Z");
        let events = vec![
            fx::work("A", "P1", day, 60, CoverageQuality::Observed),
            fx::work("A", "P2", day, 60, CoverageQuality::Observed),
            fx::work("B", "P1", day, 60, CoverageQuality::Observed),
        ];
        let spans = spans_from_events(&events).unwrap();
        let report = work_time(&spans, day, day + HOUR_MS, &Filter::default());
        assert_eq!(report.total_ms, 120 * MINUTE_MS);
        let project: BTreeMap<_, _> = report.per_project.iter().cloned().collect();
        assert_eq!(project["P1"], 90 * MINUTE_MS); // A 30 + B 60
        assert_eq!(project["P2"], 30 * MINUTE_MS);
        assert_eq!(report.unassigned_ms, 0);
        // No project on a span lands in unassigned and the total still adds up.
        let mut anon = fx::work("A", "P1", day, 30, CoverageQuality::Observed);
        anon.project = None;
        let spans = spans_from_events(&[anon]).unwrap();
        let report = work_time(&spans, day, day + HOUR_MS, &Filter::default());
        assert_eq!(report.total_ms, 30 * MINUTE_MS);
        assert_eq!(report.unassigned_ms, 30 * MINUTE_MS);
    }

    #[test]
    fn negative_spans_are_refused_not_clamped() {
        let mut bad = fx::work("A", "P1", 1_000_000, 10, CoverageQuality::Observed);
        bad.span_ms = Some(-1);
        assert!(matches!(
            spans_from_events(&[bad]),
            Err(MetricsError::NegativeSpan { span_ms: -1, .. })
        ));
    }

    #[test]
    fn two_accepted_copies_and_superseded_revisions_count_once_per_ticket() {
        let start = ms("2027-01-02T01:00:00Z");
        let mut a1 = fx::accepted("A", 1, "A", start + 1000, "t1@rev-a", "t1");
        a1.project = Some("P1".into());
        let mut a1_dup = a1.clone();
        a1_dup.origin = "mirror".into();
        a1_dup.sequence = 1;
        let a2 = {
            let mut e = fx::accepted("A", 2, "A", start + 2000, "t1@rev-b", "t1");
            e.project = Some("P1".into());
            e
        };
        let mut other = fx::accepted("B", 1, "B", start + 3000, "t2@rev-a", "t2");
        other.project = Some("P2".into());
        let events = vec![a1, a1_dup, a2, other];
        let summary = outcomes(&events, start, start + HOUR_MS);
        assert_eq!(
            summary.accepted_outcomes, 2,
            "t1 and t2, one outcome per ticket"
        );
        assert_eq!(
            summary.accepted_revisions, 3,
            "t1 has two revisions, both visible"
        );
        // Doubling every event (replay) does not inflate the totals.
        let mut doubled = events.clone();
        doubled.extend(events.clone());
        let again = outcomes(&doubled, start, start + HOUR_MS);
        assert_eq!(again, summary);
    }

    #[test]
    fn trend_splits_midnight_and_one_completion_counts_once() {
        let day = ms("2027-01-02T00:00:00Z");
        let start = day + 23 * HOUR_MS + 40 * MINUTE_MS; // 23:40
        let events = vec![
            fx::work("A", "P1", start, 40, CoverageQuality::Verified),
            fx::accepted("A", 2, "A", start + 60_000, "t1@rev-a", "t1"),
        ];
        let spans = spans_from_events(&events).unwrap();
        let bars = trend(&spans, day, day + 2 * DAY_MS, Bucket::Day);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].total_ms, 20 * MINUTE_MS, "23:40-24:00");
        assert_eq!(bars[1].total_ms, 20 * MINUTE_MS, "00:00-00:20");
        let summary = outcomes(&events, day, day + 2 * DAY_MS);
        assert_eq!(
            summary.accepted_outcomes, 1,
            "one completion across midnight"
        );
        // The same job clipped to each single day window still lands in both.
        let first = work_time(&spans, day, day + DAY_MS, &Filter::default());
        let second = work_time(&spans, day + DAY_MS, day + 2 * DAY_MS, &Filter::default());
        assert_eq!(first.total_ms, 20 * MINUTE_MS);
        assert_eq!(second.total_ms, 20 * MINUTE_MS);
    }

    #[test]
    fn dst_spring_forward_and_fall_back_keep_elapsed_time_exact() {
        // US DST starts 2026-03-08 07:00Z (02:00 EST -> 03:00 EDT): 01:30 to
        // 03:30 local is 60 elapsed minutes, not 120.
        let spring_start = ms("2026-03-08T06:30:00Z");
        let spring_end = ms("2026-03-08T07:30:00Z");
        assert_eq!((spring_end - spring_start) / MINUTE_MS, 60);
        let mut ev = fx::work("A", "P1", spring_start, 60, CoverageQuality::Observed);
        ev.occurred_at = spring_start;
        let spans = spans_from_events(&[ev]).unwrap();
        let report = work_time(&spans, spring_start, spring_end, &Filter::default());
        assert_eq!(report.total_ms, 60 * MINUTE_MS);
        // US DST ends 2026-11-01 06:00Z (02:00 EDT -> 01:00 EST): 01:30 to
        // 02:30 local is 120 elapsed minutes.
        let fall_start = ms("2026-11-01T05:30:00Z");
        let fall_end = ms("2026-11-01T07:30:00Z");
        assert_eq!((fall_end - fall_start) / MINUTE_MS, 120);
        let ev = fx::work("A", "P1", fall_start, 120, CoverageQuality::Observed);
        let spans = spans_from_events(&[ev]).unwrap();
        let report = work_time(&spans, fall_start, fall_end, &Filter::default());
        assert_eq!(report.total_ms, 120 * MINUTE_MS);
    }

    #[test]
    fn trend_previous_period_has_no_percent_from_zero_or_missing() {
        assert_eq!(percent_delta(0, 50), None);
        assert_eq!(percent_delta(-5, 50), None);
        assert_eq!(percent_delta(100, 150), Some(50.0));
        let (from, to) = (10_000, 20_000);
        assert_eq!(previous_window(from, to), (0, 10_000));
        // Empty trend still returns bars with zero coverage, not missing rows.
        let bars = trend(&[], from, to, Bucket::Hour);
        assert_eq!(
            bars.len(),
            1,
            "10s window inside the 0:00-1:00 UTC hour bucket"
        );
        assert_eq!((bars[0].start, bars[0].end), (0, to));
        assert!(bars.iter().all(|b| b.total_ms == 0 && b.per_pc.is_empty()));
    }

    #[test]
    fn quota_forecast_needs_three_samples_one_period_positive_burn_known_units() {
        let t0 = ms("2027-01-02T00:00:00Z");
        let sample = |h: i64, used: f64, allowance: Option<f64>, period: &str| QuotaSample {
            at_ms: t0 + h * HOUR_MS,
            used_units: used,
            allowance_units: allowance,
            period_id: period.into(),
        };
        let now = t0 + 5 * HOUR_MS;
        // 3 comparable samples, 10 units/hour, 150 allowance, 30 used -> 12 h left.
        let good = vec![
            sample(0, 10.0, Some(150.0), "2027-01-02"),
            sample(1, 20.0, Some(150.0), "2027-01-02"),
            sample(2, 30.0, Some(150.0), "2027-01-02"),
            sample(-24, 100.0, Some(150.0), "2027-01-01"),
            sample(-23, 120.0, Some(150.0), "2027-01-01"),
        ];
        let est = forecast_depletion(&good, now).unwrap();
        assert_eq!(est.samples, 3);
        assert_eq!(est.label, "estimate");
        assert!((est.rate_units_per_hour - 10.0).abs() < 1e-9);
        assert!((est.hours_left - 12.0).abs() < 1e-9);
        // Two samples only: hidden.
        assert!(forecast_depletion(&good[..2], now).is_none());
        // Flat burn: hidden.
        let flat = vec![
            sample(0, 10.0, Some(150.0), "p"),
            sample(1, 10.0, Some(150.0), "p"),
            sample(2, 10.0, Some(150.0), "p"),
        ];
        assert!(forecast_depletion(&flat, now).is_none());
        // Unknown units: hidden.
        let unknown = vec![
            sample(0, 10.0, None, "p"),
            sample(1, 20.0, None, "p"),
            sample(2, 30.0, None, "p"),
        ];
        assert!(forecast_depletion(&unknown, now).is_none());
    }

    #[test]
    fn review_cursor_and_report_use_the_window_after_the_last_review() {
        let t0 = ms("2027-01-02T00:00:00Z");
        let at = |m: i64| t0 + m * MINUTE_MS;
        let events = vec![
            fx::work("A", "P1", at(0), 60, CoverageQuality::Verified),
            fx::accepted("A", 2, "A", at(30), "t1@r1", "t1"),
            fx::work("A", "P1", at(90), 30, CoverageQuality::Verified),
            fx::accepted("A", 3, "A", at(100), "t2@r1", "t2"),
        ];
        let spans = spans_from_events(&events).unwrap();
        let report = review_report(&events, &spans, Some(at(60)), at(120));
        assert!(!report.window.first_review);
        assert_eq!(report.window.from, at(60));
        assert_eq!(report.window.to, at(120));
        assert_eq!(report.outcomes.accepted_outcomes, 1, "only t2 after review");
        assert_eq!(
            report.work.total_ms,
            30 * MINUTE_MS,
            "only the work after the cursor"
        );
        let first = review_report(&events, &spans, None, at(120));
        assert!(first.window.first_review);
        assert_eq!(first.outcomes.accepted_outcomes, 2);
    }

    #[test]
    fn filters_slice_by_pc_project_and_agent() {
        let t0 = ms("2027-01-02T00:00:00Z");
        let mut a = fx::work("A", "P1", t0, 60, CoverageQuality::Observed);
        a.agent = Some("buffy".into());
        let mut b = fx::work("B", "P2", t0, 30, CoverageQuality::Observed);
        b.agent = Some("astra".into());
        let spans = spans_from_events(&[a, b]).unwrap();
        let only_p2 = work_time(
            &spans,
            t0,
            t0 + HOUR_MS,
            &Filter {
                project: Some("P2".into()),
                ..Filter::default()
            },
        );
        assert_eq!(only_p2.total_ms, 30 * MINUTE_MS);
        let only_agent = work_time(
            &spans,
            t0,
            t0 + HOUR_MS,
            &Filter {
                agent: Some("buffy".into()),
                ..Filter::default()
            },
        );
        assert_eq!(only_agent.total_ms, 60 * MINUTE_MS);
        let only_pc = work_time(
            &spans,
            t0,
            t0 + HOUR_MS,
            &Filter {
                pc: Some("A".into()),
                ..Filter::default()
            },
        );
        assert_eq!(only_pc.per_pc.len(), 1);
        assert_eq!(only_pc.per_pc[0].0, "A");
    }
}
