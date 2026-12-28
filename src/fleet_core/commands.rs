//! One named destination, independent of the displayed lead. No shell or model.
use super::*;
use rusqlite::Connection;

fn send(
    db: &mut Connection,
    local: &str,
    allowed: &BTreeSet<String>,
    text: &str,
    now: i64,
) -> Result<String> {
    let usage = "Use pc NAME status, pause, resume or job TASK";
    let (name, action) = text.trim().split_once(' ').ok_or(usage)?;
    let target = key(name);
    if target != local && !allowed.contains(&target) {
        return Err("Unknown PC. Check the fleet list.".into());
    }
    let action = action.trim();
    let request = if matches!(action, "pause" | "resume" | "status") {
        format!("control {action}")
    } else if let Some(task) = action.strip_prefix("job ").filter(|s| !s.trim().is_empty()) {
        format!("job {}", task.trim())
    } else {
        return Err(usage.into());
    };
    journal::submit(db, local, &target, &request, now)
}

pub(super) fn queue(text: &str) -> Result<String> {
    let v = view();
    let local = v.local.clone();
    let peers = v.policy.peers.clone();
    drop(v);
    send(
        &mut database()?,
        &local,
        &peers,
        text,
        crate::util::now_ms(),
    )
}

pub(crate) fn cli(args: &[String]) -> i32 {
    let run = || -> Result<String> {
        let settings = crate::config::load_settings();
        let local = key(&crate::control::remote::factories::this_pc(&settings));
        let policy: Policy =
            serde_json::from_slice(&std::fs::read(home().join("fleet-core.json"))?)?;
        let mut db = database()?;
        if let [verb, id] = args
            && verb == "read"
        {
            let job = journal::jobs(&db)?
                .into_iter()
                .find(|j| j.request.id == *id && j.request.origin == local)
                .ok_or("Unknown request")?;
            return Ok(
                serde_json::json!({"id":id,"pc":job.request.target,"answer":job.answer})
                    .to_string(),
            );
        }
        let id = send(
            &mut db,
            &local,
            &policy.peers,
            &args.join(" "),
            crate::util::now_ms(),
        )?;
        Ok(serde_json::json!({"id":id,"state":"saved"}).to_string())
    };
    match run() {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            eprintln!("fail: {e}");
            1
        }
    }
}

pub(super) fn apply(
    db: &mut Connection,
    local: &str,
    controllers: &BTreeSet<String>,
    now: i64,
) -> Result<bool> {
    // The last answer authored here is the durable pause state. No separate
    // control file or scheduling authority can drift away from the receipt.
    let mut paused: bool = db.query_row(
        "SELECT coalesce((SELECT a.text='Queue paused' FROM events a JOIN events j
        ON j.origin=a.origin AND j.id=a.id AND j.target=a.actor AND j.reply=0
        WHERE a.actor=? AND a.reply=1 AND ((j.text='control pause' AND a.text='Queue paused')
        OR (j.text='control resume' AND a.text='Queue resumed')) ORDER BY a.seq DESC LIMIT 1),0)",
        [local],
        |r| r.get(0),
    )?;
    let mut q=db.prepare("SELECT j.origin,j.id,j.text,j.at FROM events j WHERE j.target=? AND j.reply=0 AND j.text LIKE 'control %'
        AND NOT EXISTS(SELECT 1 FROM events a WHERE a.actor=j.target AND a.id=j.id AND a.origin=j.origin AND a.reply=1)
        ORDER BY j.rowid")?;
    let rows = q
        .query_map([local], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(q);
    for (from, id, action, at) in rows {
        let response = if from != local && !controllers.contains(&from) {
            "Control permission required"
        } else if !(-60_000..120_000).contains(&now.saturating_sub(at)) {
            "Expired. Send again."
        } else {
            match action.as_str() {
                "control pause" => {
                    paused = true;
                    "Queue paused"
                }
                "control resume" => {
                    paused = false;
                    "Queue resumed"
                }
                "control status" if paused => "Online · queue paused",
                "control status" => "Online · queue open",
                _ => "Unknown control",
            }
        };
        journal::answer(db, local, &id, response, now)?;
    }
    Ok(paused)
}

#[test]
fn controls_require_permission_expire_and_survive_replay() {
    let mut a = journal::open(std::path::Path::new(":memory:")).unwrap();
    let mut b = journal::open(std::path::Path::new(":memory:")).unwrap();
    let peers = BTreeSet::from(["a".into(), "b".into()]);
    assert!(send(&mut a, "a", &peers, "b shell command", 1).is_err());
    for (i, (s, authorized, expected)) in [
        ("b pause", false, false),
        ("b pause", true, true),
        ("b status", true, true),
        ("b resume", true, false),
        ("b pause", true, false),
    ]
    .into_iter()
    .enumerate()
    {
        send(&mut a, "a", &peers, s, 10).unwrap();
        let batch = journal::batch(&a, "a", 0).unwrap();
        journal::receive(&mut b, "a", &batch).unwrap();
        let now = if i == 4 { 180_000 } else { 20 };
        let none = BTreeSet::new();
        assert_eq!(
            apply(&mut b, "b", if authorized { &peers } else { &none }, now).unwrap(),
            expected
        );
        assert_eq!(apply(&mut b, "b", &peers, now).unwrap(), expected);
    }
}
