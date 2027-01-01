//! finish/events: versioned local event journal for BUFFDECK-FINISH §5.
//!
//! One journal event carries UTC occurrence and observation time, PC, project,
//! ticket, run, attempt, agent, kind, evidence reference, coverage quality and
//! schema version. Summaries are redacted before they are stored. Evidence
//! paths outside the allowed root are rejected. Replaying an event or getting
//! a mirror twice does not inflate totals: `(origin, sequence)` is unique and
//! an accepted `outcome_id` counts once. Detailed rows keep 30 days; daily
//! aggregates keep 365 days, then a clear deletion control removes them.
//! Gaps in the sequence, clock skew and clock changes going backwards stay
//! visible through `gaps`, `skewed` and `clock_changes`.

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Component, Path};

pub const SCHEMA_VERSION: u32 = 1;
pub const DETAIL_RETENTION_DAYS: i64 = 30;
pub const AGGREGATE_RETENTION_DAYS: i64 = 365;
pub const DAY_MS: i64 = 86_400_000;
pub const CLOCK_SKEW_LIMIT_MS: i64 = 5 * 60_000;
pub const MAX_SUMMARY_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Work,
    Accepted,
    #[default]
    Reported,
    Reopened,
    Failed,
    Reverted,
    Idle,
    Blocked,
    Offline,
    Unobserved,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Accepted => "accepted",
            Self::Reported => "reported",
            Self::Reopened => "reopened",
            Self::Failed => "failed",
            Self::Reverted => "reverted",
            Self::Idle => "idle",
            Self::Blocked => "blocked",
            Self::Offline => "offline",
            Self::Unobserved => "unobserved",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "work" => Self::Work,
            "accepted" => Self::Accepted,
            "reported" => Self::Reported,
            "reopened" => Self::Reopened,
            "failed" => Self::Failed,
            "reverted" => Self::Reverted,
            "idle" => Self::Idle,
            "blocked" => Self::Blocked,
            "offline" => Self::Offline,
            "unobserved" => Self::Unobserved,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoverageQuality {
    Verified,
    Observed,
    Unobserved,
    Offline,
    Missing,
}

impl CoverageQuality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Observed => "observed",
            Self::Unobserved => "unobserved",
            Self::Offline => "offline",
            Self::Missing => "missing",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "verified" => Self::Verified,
            "observed" => Self::Observed,
            "unobserved" => Self::Unobserved,
            "offline" => Self::Offline,
            "missing" => Self::Missing,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub schema: u32,
    /// PC or mirror id that first saw the event. Mirrors copy it verbatim.
    pub origin: String,
    /// Monotonic sequence per origin.
    pub sequence: u64,
    /// Stable logical outcome id (for example ticket + revision).
    pub outcome_id: Option<String>,
    pub pc: String,
    pub project: Option<String>,
    pub ticket: Option<String>,
    pub run: Option<String>,
    pub attempt: Option<String>,
    pub agent: Option<String>,
    pub kind: EventKind,
    /// UTC time the event happened, milliseconds since the epoch.
    pub occurred_at: i64,
    /// UTC time this PC saw the event, milliseconds since the epoch.
    pub observed_at: i64,
    /// Elapsed length in milliseconds for `work` events. Negative is refused.
    pub span_ms: Option<i64>,
    /// Evidence reference inside the allowed roots, never a secret.
    pub evidence: Option<String>,
    pub coverage: CoverageQuality,
    /// Redacted one-line summary.
    pub summary: String,
}

impl Default for Event {
    fn default() -> Self {
        Self {
            schema: SCHEMA_VERSION,
            origin: String::new(),
            sequence: 0,
            outcome_id: None,
            pc: String::new(),
            project: None,
            ticket: None,
            run: None,
            attempt: None,
            agent: None,
            kind: EventKind::Reported,
            occurred_at: 0,
            observed_at: 0,
            span_ms: None,
            evidence: None,
            coverage: CoverageQuality::Observed,
            summary: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventError {
    SchemaVersion(u32),
    MissingField(&'static str),
    NegativeSpan(i64),
    SpanOnNonWork(EventKind),
    MissingSpan,
    EvidenceOutsideRoot(String),
    ZeroTime,
    Db(String),
}

impl std::fmt::Display for EventError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SchemaVersion(v) => write!(f, "unsupported event schema version {v}"),
            Self::MissingField(name) => write!(f, "event field {name} is required"),
            Self::NegativeSpan(ms) => write!(f, "negative span refused ({ms} ms)"),
            Self::SpanOnNonWork(k) => {
                write!(f, "span_ms only belongs on work events, got {}", k.as_str())
            }
            Self::MissingSpan => write!(f, "work event needs span_ms"),
            Self::EvidenceOutsideRoot(p) => {
                write!(f, "evidence path outside the allowed root: {p}")
            }
            Self::ZeroTime => write!(f, "occurrence and observation time are required"),
            Self::Db(message) => write!(f, "journal database error: {message}"),
        }
    }
}

impl std::error::Error for EventError {}

/// True when `evidence` stays inside `root` (or is a plain relative reference
/// when no root is given). Absolute paths outside the root and `..` are refused.
pub fn evidence_allowed(root: Option<&Path>, evidence: &str) -> bool {
    let text = evidence.trim();
    if text.is_empty() {
        return false;
    }
    if text.contains('\0') || text.contains("..") {
        return false;
    }
    let bytes = text.as_bytes();
    let absolute =
        text.starts_with('/') || text.starts_with('\\') || (bytes.len() >= 2 && bytes[1] == b':');
    let rel = Path::new(text);
    if absolute {
        let Some(root) = root else { return false };
        let joined = root.join(rel.strip_prefix("/").unwrap_or(rel));
        let norm: Vec<Component<'_>> = joined.components().collect();
        if norm.iter().any(|c| matches!(c, Component::ParentDir)) {
            return false;
        }
        let root_norm: Vec<Component<'_>> = root.components().collect();
        return norm.len() >= root_norm.len() && norm[..root_norm.len()] == root_norm[..];
    }
    rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Strip control characters, collapse spaces and redact paths, emails and
/// long secret-like tokens. Cap at 200 characters on a character boundary.
pub fn redact_summary(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut words: Vec<String> = Vec::new();
    for raw in cleaned.split_whitespace() {
        let core = raw.trim_matches(|c: char| ",;()[]{}\"'".contains(c));
        if looks_like_email(core) {
            words.push("[email]".to_string());
        } else if looks_like_path(core) {
            words.push("[path]".to_string());
        } else if looks_like_secret(core) {
            words.push("[redacted]".to_string());
        } else {
            words.push(raw.to_string());
        }
    }
    let joined = words.join(" ");
    let count = joined.chars().count();
    if count > MAX_SUMMARY_CHARS {
        let mut capped: String = joined.chars().take(MAX_SUMMARY_CHARS - 3).collect();
        capped.push_str("...");
        capped
    } else {
        joined
    }
}

fn looks_like_email(token: &str) -> bool {
    match token.split_once('@') {
        Some((user, host)) => !user.is_empty() && host.contains('.') && !host.starts_with('.'),
        None => false,
    }
}

fn looks_like_path(token: &str) -> bool {
    let bytes = token.as_bytes();
    (token.starts_with('/') && token.len() > 2)
        || (bytes.len() >= 2 && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || token.contains(":\\")
}

fn looks_like_secret(token: &str) -> bool {
    token.len() >= 40
        && token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '=' | '.'))
}

impl Event {
    /// Check schema, required fields, span sign and evidence path. Redaction is
    /// applied by `Journal::record` before storage.
    pub fn validate(&self, root: Option<&Path>) -> Result<(), EventError> {
        if self.schema != SCHEMA_VERSION {
            return Err(EventError::SchemaVersion(self.schema));
        }
        if self.origin.trim().is_empty() {
            return Err(EventError::MissingField("origin"));
        }
        if self.pc.trim().is_empty() {
            return Err(EventError::MissingField("pc"));
        }
        if self.occurred_at <= 0 || self.observed_at <= 0 {
            return Err(EventError::ZeroTime);
        }
        match (self.kind == EventKind::Work, self.span_ms) {
            (true, None) => return Err(EventError::MissingSpan),
            (true, Some(ms)) if ms < 0 => return Err(EventError::NegativeSpan(ms)),
            (false, Some(_)) => return Err(EventError::SpanOnNonWork(self.kind)),
            _ => {}
        }
        if let Some(evidence) = &self.evidence
            && !evidence_allowed(root, evidence)
        {
            return Err(EventError::EvidenceOutsideRoot(evidence.clone()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordOutcome {
    Stored,
    /// The same `(origin, sequence)` was already stored: replay or mirror copy.
    Duplicate,
    /// An accepted event with an already-known logical `outcome_id`.
    DuplicateOutcome,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Gap {
    pub origin: String,
    pub after: u64,
    pub before: u64,
    pub missing: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClockChange {
    pub origin: String,
    pub sequence: u64,
    pub previous_occurred_at: i64,
    pub occurred_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RetentionReport {
    pub rolled_outcomes: u64,
    pub rolled_work_ms: i64,
    pub deleted_events: u64,
    pub deleted_aggregate_days: u64,
}

pub struct Journal {
    pub(super) conn: Connection,
}

impl Journal {
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let journal = Self { conn };
        journal.init()?;
        Ok(journal)
    }

    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        let journal = Self { conn };
        journal.init()?;
        Ok(journal)
    }

    fn init(&self) -> rusqlite::Result<()> {
        self.conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS reviewed (
                origin TEXT NOT NULL, sequence INTEGER NOT NULL, PRIMARY KEY(origin, sequence)
             );
             CREATE TABLE IF NOT EXISTS events (
               origin TEXT NOT NULL,
               sequence INTEGER NOT NULL,
               outcome_id TEXT,
               pc TEXT NOT NULL,
               project TEXT,
               ticket TEXT,
               run TEXT,
               attempt TEXT,
               agent TEXT,
               kind TEXT NOT NULL,
               occurred_at INTEGER NOT NULL,
               observed_at INTEGER NOT NULL,
               span_ms INTEGER,
               evidence TEXT,
               coverage TEXT NOT NULL,
               summary TEXT NOT NULL,
               schema_version INTEGER NOT NULL,
               skewed INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY (origin, sequence)
             );
             CREATE TABLE IF NOT EXISTS outcomes (
               outcome_id TEXT PRIMARY KEY,
               first_seen_ms INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS aggregates (
               day INTEGER NOT NULL,
               pc TEXT NOT NULL,
               project TEXT NOT NULL,
               outcomes INTEGER NOT NULL,
               work_ms INTEGER NOT NULL,
               PRIMARY KEY (day, pc, project)
             );",
        )
    }

    /// Store one event. Duplicates and repeated accepted outcomes are kept out
    /// of totals. The summary is redacted and the evidence path is checked.
    pub fn record(
        &mut self,
        event: &Event,
        root: Option<&Path>,
    ) -> Result<RecordOutcome, EventError> {
        event.validate(root)?;
        if event.kind == EventKind::Accepted && event.outcome_id.as_deref().unwrap_or("").is_empty()
        {
            return Err(EventError::MissingField("outcome_id"));
        }
        let summary = redact_summary(&event.summary);
        let skew = (event.observed_at - event.occurred_at).abs() > CLOCK_SKEW_LIMIT_MS;
        let tx = self
            .conn
            .transaction()
            .map_err(|e| EventError::Db(e.to_string()))?;
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO events (origin, sequence, outcome_id, pc, project, ticket, run, attempt,
                   agent, kind, occurred_at, observed_at, span_ms, evidence, coverage, summary, schema_version, skewed)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                params![
                    event.origin,
                    event.sequence as i64,
                    event.outcome_id,
                    event.pc,
                    event.project,
                    event.ticket,
                    event.run,
                    event.attempt,
                    event.agent,
                    event.kind.as_str(),
                    event.occurred_at,
                    event.observed_at,
                    event.span_ms,
                    event.evidence,
                    event.coverage.as_str(),
                    summary,
                    event.schema as i64,
                    if skew { 1 } else { 0 },
                ],
            )
            .map_err(|e| EventError::Db(e.to_string()))?;
        if inserted == 0 {
            return Ok(RecordOutcome::Duplicate);
        }
        if event.kind == EventKind::Accepted {
            let outcome = event.outcome_id.clone().unwrap_or_default();
            let added = tx
                .execute(
                    "INSERT OR IGNORE INTO outcomes (outcome_id, first_seen_ms) VALUES (?1, ?2)",
                    params![outcome, event.observed_at],
                )
                .map_err(|e| EventError::Db(e.to_string()))?;
            if added == 0 {
                tx.execute(
                    "DELETE FROM events WHERE origin = ?1 AND sequence = ?2",
                    params![event.origin, event.sequence as i64],
                )
                .map_err(|e| EventError::Db(e.to_string()))?;
                tx.commit().map_err(|e| EventError::Db(e.to_string()))?;
                return Ok(RecordOutcome::DuplicateOutcome);
            }
        }
        tx.commit().map_err(|e| EventError::Db(e.to_string()))?;
        Ok(RecordOutcome::Stored)
    }

    pub fn event_count(&self) -> i64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap_or(0)
    }

    pub fn outcome_count(&self) -> i64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM outcomes", [], |r| r.get(0))
            .unwrap_or(0)
    }

    /// All stored events in origin and sequence order.
    pub fn events(&self) -> Vec<Event> {
        self.try_events().unwrap_or_default()
    }

    pub(super) fn try_events(&self) -> rusqlite::Result<Vec<Event>> {
        let mut stmt = self.conn.prepare(
            "SELECT origin, sequence, outcome_id, pc, project, ticket, run, attempt, agent, kind,
                    occurred_at, observed_at, span_ms, evidence, coverage, summary, schema_version
             FROM events ORDER BY origin, sequence",
        )?;
        let rows = stmt.query_map([], |row| {
            let kind_text: String = row.get(9)?;
            let coverage_text: String = row.get(14)?;
            let sequence: i64 = row.get(1)?;
            Ok(Event {
                schema: row.get::<_, i64>(16)? as u32,
                origin: row.get(0)?,
                sequence: sequence as u64,
                outcome_id: row.get(2)?,
                pc: row.get(3)?,
                project: row.get(4)?,
                ticket: row.get(5)?,
                run: row.get(6)?,
                attempt: row.get(7)?,
                agent: row.get(8)?,
                kind: EventKind::parse(&kind_text).unwrap_or_default(),
                occurred_at: row.get(10)?,
                observed_at: row.get(11)?,
                span_ms: row.get(12)?,
                evidence: row.get(13)?,
                coverage: CoverageQuality::parse(&coverage_text)
                    .unwrap_or(CoverageQuality::Observed),
                summary: row.get(15)?,
            })
        })?;
        rows.collect()
    }

    /// Events whose observation time is far from the occurrence time.
    pub fn skewed(&self) -> Vec<(String, u64, i64)> {
        let mut out = Vec::new();
        let Ok(mut stmt) = self.conn.prepare(
            "SELECT origin, sequence, observed_at - occurred_at FROM events WHERE skewed = 1 ORDER BY origin, sequence",
        ) else {
            return out;
        };
        let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? as u64,
                r.get::<_, i64>(2)?,
            ))
        }) else {
            return out;
        };
        for row in rows.flatten() {
            out.push(row);
        }
        out
    }

    /// Holes in the per-origin sequence: a missing source shows up here.
    pub fn gaps(&self) -> Vec<Gap> {
        let mut out = Vec::new();
        let mut last: Option<(String, u64)> = None;
        for ev in self.events() {
            if let Some((origin, prev)) = &last
                && *origin == ev.origin
                && ev.sequence > prev + 1
            {
                out.push(Gap {
                    origin: ev.origin.clone(),
                    after: *prev,
                    before: ev.sequence,
                    missing: ev.sequence - prev - 1,
                });
            }
            last = Some((ev.origin.clone(), ev.sequence));
        }
        out
    }

    /// Occurrence time going backwards inside one origin (clock change).
    pub fn clock_changes(&self) -> Vec<ClockChange> {
        let mut out = Vec::new();
        let mut last: Option<(String, u64, i64)> = None;
        for ev in self.events() {
            if let Some((origin, seq, prev_time)) = &last {
                if *origin == ev.origin && ev.occurred_at < *prev_time {
                    out.push(ClockChange {
                        origin: ev.origin.clone(),
                        sequence: ev.sequence,
                        previous_occurred_at: *prev_time,
                        occurred_at: ev.occurred_at,
                    });
                }
                let _ = seq;
            }
            last = Some((ev.origin.clone(), ev.sequence, ev.occurred_at));
        }
        out
    }

    /// Roll detailed rows older than 30 days into daily aggregates, delete the
    /// detail, and drop aggregate days older than 365 days.
    pub fn apply_retention(&mut self, now_ms: i64) -> rusqlite::Result<RetentionReport> {
        let detail_cutoff = now_ms - DETAIL_RETENTION_DAYS * DAY_MS;
        let aggregate_cutoff_day = utc_day(now_ms - AGGREGATE_RETENTION_DAYS * DAY_MS);
        let mut report = RetentionReport::default();
        let old: Vec<Event> = self
            .try_events()?
            .into_iter()
            .filter(|e| e.observed_at < detail_cutoff)
            .collect();
        let tx = self.conn.transaction()?;
        for ev in &old {
            if ev.kind == EventKind::Accepted {
                let day = utc_day(ev.occurred_at);
                upsert_aggregate(&tx, day, &ev.pc, ev.project.as_deref().unwrap_or(""), 1, 0)?;
                report.rolled_outcomes += 1;
            }
            if ev.kind == EventKind::Work {
                let total = ev.span_ms.unwrap_or(0).max(0);
                let mut cursor = ev.occurred_at;
                let mut left = total;
                while left > 0 {
                    let day = utc_day(cursor);
                    let day_end = (day + 1) * DAY_MS;
                    let chunk = left.min(day_end - cursor).max(1);
                    upsert_aggregate(
                        &tx,
                        day,
                        &ev.pc,
                        ev.project.as_deref().unwrap_or(""),
                        0,
                        chunk,
                    )?;
                    report.rolled_work_ms += chunk;
                    left -= chunk;
                    cursor += chunk;
                }
            }
        }
        for ev in &old {
            tx.execute(
                "DELETE FROM events WHERE origin = ?1 AND sequence = ?2",
                params![ev.origin, ev.sequence as i64],
            )?;
            report.deleted_events += 1;
        }
        let removed = tx.execute(
            "DELETE FROM aggregates WHERE day < ?1",
            params![aggregate_cutoff_day],
        )?;
        report.deleted_aggregate_days = removed as u64;
        tx.commit()?;
        Ok(report)
    }

    /// Clear deletion control: removes all detailed events and aggregates.
    pub fn delete_all(&mut self) -> rusqlite::Result<()> {
        self.conn
            .execute_batch("BEGIN IMMEDIATE; DELETE FROM reviewed; DELETE FROM events; DELETE FROM outcomes; DELETE FROM aggregates; COMMIT;")
    }
}

fn upsert_aggregate(
    tx: &rusqlite::Transaction<'_>,
    day: i64,
    pc: &str,
    project: &str,
    outcomes: i64,
    work_ms: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO aggregates (day, pc, project, outcomes, work_ms) VALUES (?1,?2,?3,?4,?5)
         ON CONFLICT(day, pc, project) DO UPDATE SET outcomes = outcomes + excluded.outcomes,
           work_ms = work_ms + excluded.work_ms",
        params![day, pc, project, outcomes, work_ms],
    )?;
    Ok(())
}

/// UTC day index (days since 1970-01-01) for a timestamp in milliseconds.
pub fn utc_day(ms: i64) -> i64 {
    ms.div_euclid(DAY_MS)
}

/// Map one legacy schema-1 activity row into a journal event. Accepts
/// `{"pc","project","state","start_ms","end_ms","observed_ms","outcome_id","ticket","agent"}`.
/// `state`: `working`/`verified` -> `work` span (negative spans are refused),
/// `accepted` -> accepted outcome, `reported`/`reopened`/`failed`/`reverted`
/// map to the same kind, anything else becomes `reported`.
pub fn migrate_legacy_row(row: &Value, origin: &str, sequence: u64) -> Result<Event, EventError> {
    let pc = row.get("pc").and_then(Value::as_str).unwrap_or("").trim();
    if pc.is_empty() {
        return Err(EventError::MissingField("pc"));
    }
    let state = row
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("reported")
        .to_ascii_lowercase();
    let start = row
        .get("start_ms")
        .and_then(Value::as_i64)
        .or_else(|| row.get("end_ms").and_then(Value::as_i64))
        .unwrap_or(0);
    let end = row.get("end_ms").and_then(Value::as_i64).unwrap_or(start);
    let observed = row
        .get("observed_ms")
        .and_then(Value::as_i64)
        .unwrap_or(if end > 0 { end } else { start });
    let text = |key: &str| row.get(key).and_then(Value::as_str).map(str::to_string);
    let (kind, span_ms, occurred_at) = match state.as_str() {
        "working" | "in_progress" | "running" | "verified" | "work" => {
            let span = end - start;
            if span < 0 {
                return Err(EventError::NegativeSpan(span));
            }
            (EventKind::Work, Some(span), start)
        }
        "accepted" => (EventKind::Accepted, None, end),
        "reopened" => (EventKind::Reopened, None, end),
        "failed" => (EventKind::Failed, None, end),
        "reverted" => (EventKind::Reverted, None, end),
        _ => (EventKind::Reported, None, end),
    };
    Ok(Event {
        schema: SCHEMA_VERSION,
        origin: origin.to_string(),
        sequence,
        outcome_id: text("outcome_id"),
        pc: pc.to_string(),
        project: text("project"),
        ticket: text("ticket"),
        run: text("run"),
        attempt: text("attempt"),
        agent: text("agent"),
        kind,
        occurred_at,
        observed_at: observed,
        span_ms,
        evidence: text("evidence"),
        coverage: if state == "verified" {
            CoverageQuality::Verified
        } else {
            CoverageQuality::Observed
        },
        summary: text("summary").unwrap_or_else(|| format!("legacy {state}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(seq: u64) -> Event {
        Event {
            origin: "asus".into(),
            sequence: seq,
            pc: "asus".into(),
            occurred_at: 1_000_000 + seq as i64 * 1000,
            observed_at: 1_000_000 + seq as i64 * 1000,
            ..Event::default()
        }
    }

    #[test]
    fn replay_and_mirror_copies_do_not_inflate_totals() {
        let mut journal = Journal::open_in_memory().unwrap();
        let mut e = base(1);
        e.kind = EventKind::Accepted;
        e.outcome_id = Some("ticket-1@rev-a".into());
        e.ticket = Some("ticket-1".into());
        assert_eq!(journal.record(&e, None).unwrap(), RecordOutcome::Stored);
        assert_eq!(journal.record(&e, None).unwrap(), RecordOutcome::Duplicate);
        // a mirror copy that reaches us as another sequence but the same
        // stable logical outcome id still counts once.
        let mut copy = e.clone();
        copy.origin = "mirror-aw".into();
        copy.sequence = 9;
        assert_eq!(
            journal.record(&copy, None).unwrap(),
            RecordOutcome::DuplicateOutcome
        );
        assert_eq!(journal.event_count(), 1);
        assert_eq!(journal.outcome_count(), 1);
    }

    #[test]
    fn negative_span_and_bad_evidence_are_refused() {
        let mut journal = Journal::open_in_memory().unwrap();
        let mut e = base(1);
        e.kind = EventKind::Work;
        e.span_ms = Some(-5);
        assert_eq!(journal.record(&e, None), Err(EventError::NegativeSpan(-5)));
        let mut e = base(2);
        e.kind = EventKind::Work;
        e.span_ms = Some(1000);
        e.evidence = Some("../../etc/passwd".into());
        assert!(matches!(
            journal.record(&e, None),
            Err(EventError::EvidenceOutsideRoot(_))
        ));
        assert_eq!(journal.event_count(), 0);
    }

    #[test]
    fn summary_is_redacted_before_storage() {
        let mut journal = Journal::open_in_memory().unwrap();
        let mut e = base(1);
        e.summary = "ok /home/bindles/secret token for alex@example.com key abcdefghijklmnopqrstuvwxyz0123456789ABCDEF".into();
        journal.record(&e, None).unwrap();
        let stored = &journal.events()[0].summary;
        assert!(!stored.contains("bindles"));
        assert!(!stored.contains("alex@example.com"));
        assert!(!stored.contains("abcdefghijklmnopqrstuvwxyz"));
        assert!(stored.contains("[path]"));
        assert!(stored.contains("[email]"));
        assert!(stored.contains("[redacted]"));
    }

    #[test]
    fn gaps_skew_and_clock_changes_stay_visible() {
        let mut journal = Journal::open_in_memory().unwrap();
        for seq in [1u64, 2, 5] {
            let mut e = base(seq);
            if seq == 5 {
                e.occurred_at = 500_000; // earlier than sequence 2
                e.observed_at = 5_000_000; // and a large skew
            }
            journal.record(&e, None).unwrap();
        }
        let gaps = journal.gaps();
        assert_eq!(gaps.len(), 1);
        assert_eq!((gaps[0].after, gaps[0].before, gaps[0].missing), (2, 5, 2));
        let skew = journal.skewed();
        assert_eq!(skew.len(), 1);
        assert_eq!(skew[0].1, 5);
        let changes = journal.clock_changes();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].sequence, 5);
    }

    #[test]
    fn retention_rolls_detail_into_daily_aggregates_and_honours_the_window() {
        let mut journal = Journal::open_in_memory().unwrap();
        let day = 20_000i64;
        let start = day * DAY_MS + 23 * 3_600_000 + 40 * 60_000; // 23:40 UTC
        let mut work = base(1);
        work.kind = EventKind::Work;
        work.occurred_at = start;
        work.observed_at = start;
        work.span_ms = Some(40 * 60_000); // 23:40 -> 00:20 next day
        work.project = Some("p1".into());
        journal.record(&work, None).unwrap();
        let mut acc = base(2);
        acc.kind = EventKind::Accepted;
        acc.outcome_id = Some("t1@r1".into());
        acc.ticket = Some("t1".into());
        acc.occurred_at = start;
        acc.observed_at = start;
        journal.record(&acc, None).unwrap();
        let now = (day + 31) * DAY_MS;
        let report = journal.apply_retention(now).unwrap();
        assert_eq!(report.deleted_events, 2);
        assert_eq!(report.rolled_work_ms, 40 * 60_000);
        assert_eq!(report.rolled_outcomes, 1);
        assert_eq!(journal.event_count(), 0);
        // 365-day window drops the aggregates only after the longer window.
        let kept = journal.apply_retention(now).unwrap();
        assert_eq!(kept.deleted_aggregate_days, 0);
        let dropped = journal.apply_retention((day + 366) * DAY_MS).unwrap();
        assert_eq!(dropped.deleted_aggregate_days, 2); // two days for the split span
        journal.delete_all().unwrap();
        assert_eq!(journal.event_count(), 0);
        assert_eq!(journal.outcome_count(), 0);
    }

    #[test]
    fn legacy_row_migration_keeps_schema_one_readable() {
        let row = serde_json::json!({
            "pc": "asus", "project": "buffdeck", "state": "in_progress",
            "start_ms": 1000, "end_ms": 61000, "observed_ms": 62000
        });
        let ev = migrate_legacy_row(&row, "legacy-asus", 7).unwrap();
        assert_eq!(ev.kind, EventKind::Work);
        assert_eq!(ev.span_ms, Some(60000));
        assert_eq!(ev.sequence, 7);
        assert_eq!(ev.schema, SCHEMA_VERSION);
        let bad =
            serde_json::json!({"pc": "asus", "state": "working", "start_ms": 5000, "end_ms": 4000});
        assert_eq!(
            migrate_legacy_row(&bad, "legacy-asus", 8),
            Err(EventError::NegativeSpan(-1000))
        );
    }
}
