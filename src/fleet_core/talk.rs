//! One question, one answer. Agents explicitly pull their own mail.
//! A label is a mailbox on a trusted PC, not an authentication boundary.
use super::{BTreeSet, Deserialize, Policy, Result, Serialize, database, home, journal, key};
use journal::{Event, answer, query_jobs, submit};
use rusqlite::Connection;

#[derive(Serialize, Deserialize)]
pub(super) struct Question {
    pub from: String,
    pub to: String,
    pub question: String,
    #[serde(default)]
    pub project: String,
}

pub(super) fn parse(e: &Event) -> Option<Question> {
    serde_json::from_str(e.text.strip_prefix("talk ")?).ok()
}

fn label(raw: &str) -> Result<String> {
    if raw.is_empty()
        || raw.len() > 64
        || !raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err("Use letters, numbers, dots, underscores or hyphens for an agent name.".into());
    }
    Ok(key(raw))
}

pub(super) fn run(
    db: &mut Connection,
    local: &str,
    peers: &BTreeSet<String>,
    args: &[String],
) -> Result<serde_json::Value> {
    let now = crate::util::now_ms();
    let usage = "Use ctl talk ask FROM TO[@PC] [#project] QUESTION | inbox NAME [#project] | reply NAME ID ANSWER | read NAME ID";
    let Some((verb, rest)) = args.split_first() else {
        return Err(usage.into());
    };
    let Some(name) = rest.first() else {
        return Err(usage.into());
    };
    let name = label(name)?;
    if verb == "ask" && rest.len() >= 3 {
        let (to, pc) = rest[1].split_once('@').unwrap_or((&rest[1], local));
        let pc = key(pc);
        if pc != local && !peers.contains(&pc) {
            return Err("Unknown fleet PC".into());
        }
        let project = rest[2].strip_prefix('#').map(label).transpose()?;
        let question = rest[2 + usize::from(project.is_some())..].join(" ");
        if question.trim().is_empty() || question.chars().any(char::is_control) {
            return Err("Use a single line question".into());
        }
        let payload = Question {
            from: name,
            to: label(to)?,
            project: project.unwrap_or_default(),
            question,
        };
        let text = format!("talk {}", serde_json::to_string(&payload)?);
        let id = submit(db, local, &pc, &text, now)?;
        return Ok(serde_json::json!({"id":id,"state":"saved"}));
    }
    let mut inbox = Vec::new();
    let listing = verb == "inbox" && rest.len() <= 2;
    let filter = if listing {
        rest.get(1)
            .map(|s| label(s.trim_start_matches('#')))
            .transpose()?
    } else {
        None
    };
    let id = if listing {
        None
    } else {
        Some(rest.get(1).ok_or(usage)?.as_str())
    };
    for j in query_jobs(db, Some((local, id)))? {
        let e = j.request;
        let Some(q) = parse(&e) else { continue };
        let addressed = e.target == local && q.to == name;
        let sent = e.origin == local && q.from == name;
        if listing {
            if filter.as_ref().is_some_and(|p| p != &q.project) {
                continue;
            }
            if addressed && j.answer.is_none() {
                inbox.push(serde_json::json!({"id":e.id,"project":q.project,"from":format!("{}@{}",q.from,e.origin),"question":q.question,"at":e.at}));
            } else if sent && let Some(reply) = j.answer {
                inbox.push(serde_json::json!({"id":e.id,"project":q.project,"from":format!("{}@{}",q.to,e.target),"answer":reply}));
            }
        } else if rest.get(1) == Some(&e.id) {
            if verb == "read" && rest.len() == 2 && sent {
                if j.answer.is_some() {
                    db.execute("INSERT OR IGNORE INTO read_replies VALUES(?)", [&e.id])?;
                }
                return Ok(
                    serde_json::json!({"id":e.id,"project":q.project,"question":q.question,"answer":j.answer}),
                );
            }
            if verb == "reply" && rest.len() >= 3 && addressed {
                answer(db, local, &e.id, &rest[2..].join(" "), now)?;
                return Ok(serde_json::json!({"id":e.id,"state":"answered"}));
            }
        }
    }
    if listing {
        return Ok(serde_json::Value::Array(inbox));
    }
    Err(format!("No matching question for {name}. {usage}").into())
}

pub(crate) fn cli(args: &[String]) -> i32 {
    let invoke = || -> Result<_> {
        let path = home().join("fleet-core.json");
        let policy: Policy = if path.try_exists()? {
            serde_json::from_slice(&std::fs::read(path)?)?
        } else {
            Policy::default()
        };
        std::fs::create_dir_all(home())?;
        let settings = crate::config::load_settings();
        let pc = key(&crate::control::remote::factories::this_pc(&settings));
        run(&mut database()?, &pc, &policy.peers, args)
    };
    match invoke() {
        Ok(v) => {
            println!("{v}");
            0
        }
        Err(e) => {
            eprintln!("fail: {e}");
            1
        }
    }
}

#[test]
fn question_and_reply_cross_two_journals_once() {
    let mut a = journal::open(std::path::Path::new(":memory:")).unwrap();
    let mut b = journal::open(std::path::Path::new(":memory:")).unwrap();
    let peers = BTreeSet::from(["a".to_string(), "b".to_string()]);
    let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    let saved = run(
        &mut a,
        "a",
        &peers,
        &args("ask blue red@b #workshop Is the test finished?"),
    )
    .unwrap();
    let id = saved["id"].as_str().unwrap();
    let page = journal::batch(&a, "a", 0).unwrap();
    journal::receive(&mut b, "a", &page).unwrap();
    assert_eq!(
        run(&mut b, "b", &peers, &args("inbox red")).unwrap()[0]["id"],
        id
    );
    assert!(run(&mut b, "b", &peers, &args(&format!("reply green {id} yes"))).is_err());
    assert_eq!(
        run(&mut b, "b", &peers, &args("inbox red #other")).unwrap(),
        serde_json::json!([])
    );
    let reply = args(&format!("reply red {id} All clear"));
    run(&mut b, "b", &peers, &reply).unwrap();
    assert!(run(&mut b, "b", &peers, &reply).is_err());
    journal::receive(&mut a, "b", &journal::batch(&b, "b", 0).unwrap()).unwrap();
    assert_eq!(
        run(&mut a, "a", &peers, &args("inbox blue #workshop")).unwrap()[0]["answer"],
        "All clear"
    );
    assert_eq!(
        run(&mut a, "a", &peers, &args(&format!("read blue {id}"))).unwrap()["answer"],
        "All clear"
    );
    assert_eq!(
        run(&mut a, "a", &peers, &args("inbox blue")).unwrap(),
        serde_json::json!([])
    );
}
