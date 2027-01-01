//! Local review history. A ledger completion is a report, never acceptance
//! or evidence of a measured work interval.
use super::events::{DAY_MS, DETAIL_RETENTION_DAYS, Event, EventKind, Journal, redact_summary};
use crate::agent_stats::{FlockJobsData, read_flock_jobs};
use chrono::{DateTime, Days, Local, TimeZone, Timelike};
use std::{collections::HashSet, path::Path};

pub type Key = (String, i64);

#[derive(Default)]
pub struct History {
    pub entries: Vec<Event>,
    pub reviewed: HashSet<Key>,
    pub available: bool,
    pub invalid: usize,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    New,
    Today,
    Night,
    Week,
    Month,
}

pub fn bounds<T: TimeZone>(now: DateTime<T>, period: Period) -> Option<(i64, i64)> {
    let day = now.date_naive();
    let zone = now.timezone();
    let at = |date: chrono::NaiveDate, h| {
        Some(
            zone.from_local_datetime(&date.and_hms_opt(h, 0, 0)?)
                .earliest()?
                .timestamp_millis(),
        )
    };
    let end = now.timestamp_millis().saturating_add(1);
    if period == Period::Night {
        let start = if now.hour() >= 22 {
            day
        } else {
            day.pred_opt()?
        };
        return Some((at(start, 22)?, end.min(at(start.succ_opt()?, 8)?)));
    }
    let days = match period {
        Period::New => return Some((0, end)),
        Period::Week => 6,
        Period::Month => 29,
        _ => 0,
    };
    Some((at(day.checked_sub_days(Days::new(days))?, 0)?, end))
}

pub fn window(now: i64, period: Period) -> Option<(i64, i64)> {
    bounds(
        DateTime::from_timestamp_millis(now)?.with_timezone(&Local),
        period,
    )
}

pub fn key(e: &Event) -> Key {
    (e.origin.clone(), e.sequence as i64)
}

impl History {
    pub fn rows(&self, period: Period, from: i64, to: i64) -> Vec<&Event> {
        self.entries
            .iter()
            .filter(|e| {
                (from..to).contains(&e.occurred_at)
                    && (period != Period::New || !self.reviewed.contains(&key(e)))
            })
            .collect()
    }
}

fn collect(db: &mut Journal, source: &FlockJobsData, now: i64) -> Result<History, String> {
    db.apply_retention(now).map_err(|e| e.to_string())?;
    let mut invalid = 0;
    for row in &source.rows {
        let kind = match row.state.as_str() {
            "done" => EventKind::Reported,
            "blocked" | "parked" => EventKind::Blocked,
            "failed" => EventKind::Failed,
            _ => continue,
        };
        let Some(at) = row.updated_ms.filter(|&t| t > 0 && t <= now) else {
            invalid += 1;
            continue;
        };
        if at < now.saturating_sub(DETAIL_RETENTION_DAYS * DAY_MS) {
            continue;
        }
        let id = redact_summary(&row.id);
        let pc = redact_summary(&row.owner);
        if id.is_empty() || pc.is_empty() {
            invalid += 1;
            continue;
        }
        // Mirrored rows share an identity even if the owner or update time changed.
        let digest = super::evidence::sha256_hex(row.id.as_bytes());
        let event = Event {
            origin: format!("flock/{digest}/{}", kind.as_str()),
            sequence: row.attempt.unwrap_or(0).min(i64::MAX as u64),
            pc,
            ticket: Some(id.clone()),
            attempt: row.attempt.map(|v| v.to_string()),
            occurred_at: at,
            observed_at: now,
            kind,
            summary: id,
            ..Default::default()
        };
        db.record(&event, None).map_err(|e| format!("{e:?}"))?;
    }
    read(db, source.found, invalid).map_err(|e| e.to_string())
}

fn read(db: &Journal, available: bool, invalid: usize) -> rusqlite::Result<History> {
    db.conn.execute("DELETE FROM reviewed WHERE NOT EXISTS (SELECT 1 FROM events e WHERE e.origin=reviewed.origin AND e.sequence=reviewed.sequence)",[])?;
    let mut stmt = db.conn.prepare("SELECT origin,sequence FROM reviewed")?;
    let reviewed = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut entries = db.try_events()?;
    entries.sort_by_key(|e| std::cmp::Reverse(e.occurred_at));
    Ok(History {
        entries,
        reviewed,
        available,
        invalid,
    })
}

fn open(home: &Path) -> Result<Journal, String> {
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    Journal::open(&home.join("review-history.sqlite3")).map_err(|e| e.to_string())
}

pub fn refresh(now: i64) -> Result<History, String> {
    let mut db = open(&crate::config::buffdeck_home())?;
    collect(&mut db, &read_flock_jobs(&crate::workers::flock_dir()), now)
}

pub fn clear() -> Result<(), String> {
    open(&crate::config::buffdeck_home())?
        .delete_all()
        .map_err(|e| e.to_string())
}

fn acknowledge(db: &mut Journal, keys: &[Key]) -> rusqlite::Result<()> {
    let tx = db.conn.transaction()?;
    for (origin, sequence) in keys {
        tx.execute("INSERT OR IGNORE INTO reviewed SELECT origin,sequence FROM events WHERE origin=?1 AND sequence=?2",rusqlite::params![origin,sequence])?;
    }
    tx.commit()
}

pub fn mark(keys: &[Key]) -> Result<(), String> {
    acknowledge(&mut open(&crate::config::buffdeck_home())?, keys).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_stats::parse_ledger;
    #[test]
    fn reports_survive_restart_without_counting_mirrors_or_hiding_late_jobs() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = open(dir.path()).unwrap();
        let now = DateTime::parse_from_rfc3339("2027-01-01T07:00:00Z")
            .unwrap()
            .timestamp_millis();
        let mut feed = FlockJobsData {
            found: true,
            rows: parse_ledger(
                "A | asus | done | private | 2027-01-01T06:00:00Z | attempt=1\nA | aw | done | mirror | 2027-01-01T06:01:00Z | attempt=1\nX | asus | done | bad | unknown",
            ),
            ..Default::default()
        };
        let h = collect(&mut db, &feed, now).unwrap();
        assert_eq!(h.entries.len(), 1);
        assert_eq!(h.invalid, 1);
        assert_eq!(h.entries[0].summary, "A");
        assert_eq!(h.entries[0].kind, EventKind::Reported);
        assert_eq!(db.outcome_count(), 0);
        let visible = key(&h.entries[0]);
        feed.rows.extend(parse_ledger(
            "B | aw | blocked | late | 2027-01-01T03:00:00Z",
        ));
        collect(&mut db, &feed, now).unwrap();
        acknowledge(&mut db, &[visible]).unwrap();
        drop(db);
        let h = collect(&mut open(dir.path()).unwrap(), &Default::default(), now).unwrap();
        assert!(!h.available);
        let new = h.rows(Period::New, 0, now);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].summary, "B");
        assert_eq!(h.rows(Period::Today, 0, now).len(), 2);
    }
    #[test]
    fn night_clips_before_eight_and_uses_previous_night_at_noon() {
        for (hour, hours) in [(1, 3), (8, 10), (12, 10), (22, 0), (23, 1)] {
            let now = chrono::Utc
                .with_ymd_and_hms(2027, 1, 1, hour, 0, 0)
                .unwrap();
            let (start, end) = bounds(now, Period::Night).unwrap();
            assert_eq!((end - start) / 3_600_000, hours);
        }
    }
}
