//! Only a job's author can assign it. Only the named PC can answer.
//! Each PC pushes its own ordered stream directly to every trusted peer.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
pub(super) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(super) struct Event {
    pub seq: i64,
    pub id: String,
    pub origin: String,
    pub target: String,
    pub text: String,
    pub at: i64,
    pub reply: bool,
}
impl Event {
    fn author(&self) -> &str {
        if self.reply {
            &self.target
        } else {
            &self.origin
        }
    }
    fn validate(&self) -> Result<()> {
        if self.id.len() != 32
            || !self.id.bytes().all(|b| b.is_ascii_hexdigit())
            || self.text.trim().is_empty()
            || self.text.len() > 2048
            || self.text.chars().any(char::is_control)
            || [&self.origin, &self.target]
                .iter()
                .any(|s| s.trim().is_empty() || s.len() > 128 || s.chars().any(char::is_control))
        {
            return Err("Invalid job or answer. Use one line up to 2048 bytes.".into());
        }
        Ok(())
    }
}

pub(super) fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_millis(500))?;
    db.execute_batch(
        "PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS events(
        actor TEXT NOT NULL, seq INTEGER NOT NULL, id TEXT NOT NULL, origin TEXT NOT NULL,
        target TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL, reply INTEGER NOT NULL,
        PRIMARY KEY(actor,seq), UNIQUE(origin,id,actor,reply));
        CREATE TABLE IF NOT EXISTS read_replies(id TEXT PRIMARY KEY);
        CREATE INDEX IF NOT EXISTS jobs ON events(reply,at);
        CREATE TABLE IF NOT EXISTS wakes(target TEXT PRIMARY KEY, job TEXT NOT NULL, at INTEGER NOT NULL);",
    )?;
    Ok(db)
}

pub(super) fn cursor(db: &Connection, actor: &str) -> Result<i64> {
    Ok(db.query_row(
        "SELECT coalesce(max(seq),0) FROM events WHERE actor=?",
        [actor],
        |r| r.get(0),
    )?)
}
fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        seq: r.get(0)?,
        id: r.get(1)?,
        origin: r.get(2)?,
        target: r.get(3)?,
        text: r.get(4)?,
        at: r.get(5)?,
        reply: r.get(6)?,
    })
}
pub(super) fn batch(db: &Connection, local: &str, after: i64) -> Result<Vec<Event>> {
    let mut q=db.prepare("SELECT seq,id,origin,target,text,at,reply FROM events WHERE actor=? AND seq>? ORDER BY seq LIMIT 8")?;
    Ok(q.query_map(params![local, after], row)?
        .collect::<rusqlite::Result<_>>()?)
}
fn insert(db: &Connection, e: &Event) -> Result<()> {
    e.validate()?;
    db.execute(
        "INSERT INTO events VALUES(?,?,?,?,?,?,?,?)",
        params![
            e.author(),
            e.seq,
            e.id,
            e.origin,
            e.target,
            e.text,
            e.at,
            e.reply
        ],
    )?;
    Ok(())
}
pub(super) fn receive(db: &mut Connection, peer: &str, events: &[Event]) -> Result<()> {
    if events.is_empty() {
        return Ok(());
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut last = cursor(&tx, peer)?;
    for e in events {
        if e.author() != peer || e.seq <= 0 || e.seq > last + 1 {
            return Err("Unexpected sender or sequence gap".into());
        }
        if e.seq <= last {
            continue;
        }
        insert(&tx, e)?;
        last = e.seq;
    }
    tx.commit()?;
    super::runtime::changed();
    Ok(())
}
pub(super) fn submit(
    db: &mut Connection,
    local: &str,
    target: &str,
    text: &str,
    at: i64,
) -> Result<String> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let id = tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| {
        r.get::<_, String>(0)
    })?;
    insert(
        &tx,
        &Event {
            seq: cursor(&tx, local)? + 1,
            id: id.clone(),
            origin: local.into(),
            target: target.into(),
            text: text.into(),
            at,
            reply: false,
        },
    )?;
    tx.commit()?;
    super::runtime::changed();
    Ok(id)
}
pub(super) fn answer(
    db: &mut Connection,
    local: &str,
    id: &str,
    text: &str,
    at: i64,
) -> Result<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut q=tx.prepare("SELECT seq,id,origin,target,text,at,reply FROM events WHERE reply=0 AND target=? AND id LIKE ? || '%'")?;
    if id.len() < 8 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use the job number on BOARD".into());
    }
    let mut matches = q.query_map(params![local, id], row)?;
    let Some(job) = matches.next() else {
        return Err("No matching job on this PC".into());
    };
    if matches.next().is_some() {
        return Err("Ambiguous job number".into());
    }
    drop(matches);
    drop(q);
    insert(
        &tx,
        &Event {
            seq: cursor(&tx, local)? + 1,
            text: text.into(),
            at,
            reply: true,
            ..job?
        },
    )?;
    tx.commit()?;
    super::runtime::changed();
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Job {
    pub request: Event,
    pub answer: Option<String>,
}
pub(super) fn jobs(db: &Connection) -> Result<Vec<Job>> {
    query_jobs(db, None)
}
pub(super) fn query_jobs(db: &Connection, mail: Option<(&str, Option<&str>)>) -> Result<Vec<Job>> {
    // A reply can arrive before the request on a third PC. Join by both
    // identities so a different peer can never complete someone else's job.
    let mut q = db.prepare(
        "SELECT j.seq,j.id,j.origin,j.target,j.text,j.at,j.reply,a.text
        FROM events j LEFT JOIN events a ON a.origin=j.origin AND a.id=j.id
        AND a.actor=j.target AND a.reply=1 WHERE j.reply=0
        AND (?1 IS NULL OR (substr(j.text,1,5)='talk ' AND
            ((?2 IS NOT NULL AND j.id=?2) OR (?2 IS NULL AND
              ((j.target=?1 AND a.text IS NULL) OR
               (j.origin=?1 AND a.text IS NOT NULL AND NOT EXISTS(SELECT 1 FROM read_replies WHERE id=j.id)))))))
        ORDER BY j.at DESC,j.id",
    )?;
    Ok(
        q.query_map(params![mail.map(|m| m.0), mail.and_then(|m| m.1)], |r| {
            Ok(Job {
                request: row(r)?,
                answer: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?,
    )
}

// Reserve before sending. A new job and a cooldown are both required to rearm.
pub(super) fn reserve_wake(db: &Connection, pc: &str, job: &str, now: i64) -> Result<bool> {
    Ok(db.execute("INSERT INTO wakes VALUES(?,?,?) ON CONFLICT(target) DO UPDATE SET job=excluded.job, at=excluded.at WHERE wakes.job!=excluded.job AND excluded.at-wakes.at>=1800000", params![pc,job,now])? == 1)
}
pub(super) fn import(
    db: &mut Connection,
    local: &str,
    id: &str,
    target: &str,
    text: &str,
    at: i64,
) -> Result<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let previous = tx
        .query_row(
            "SELECT text FROM events WHERE origin=? AND id=? AND reply=0",
            params![local, id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    if let Some(previous) = previous {
        if previous != text {
            return Err("Job number already used".into());
        }
    } else {
        insert(
            &tx,
            &Event {
                seq: cursor(&tx, local)? + 1,
                id: id.into(),
                origin: local.into(),
                target: target.into(),
                text: text.into(),
                at,
                reply: false,
            },
        )?;
    }
    tx.commit()?;
    super::runtime::changed();
    Ok(())
}
