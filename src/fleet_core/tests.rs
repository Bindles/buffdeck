use super::*;
use journal::{answer, batch, cursor, jobs, open, receive, submit};
fn db() -> rusqlite::Connection {
    open(std::path::Path::new(":memory:")).unwrap()
}

#[test]
fn lost_ack_replay_and_out_of_order_answer_converge() {
    let (mut a, mut b, mut c) = (db(), db(), db());
    let id = submit(&mut a, "a", "b", "work on app", 10).unwrap();
    let send = batch(&a, "a", 0).unwrap();
    for _ in 0..2 {
        receive(&mut b, "a", &send).unwrap()
    }
    assert!(answer(&mut b, "c", &id, "wrong", 11).is_err());
    answer(&mut b, "b", &id, "ready", 12).unwrap();
    assert!(answer(&mut b, "b", &id, "twice", 13).is_err());
    let reply = batch(&b, "b", 0).unwrap();
    receive(&mut c, "b", &reply).unwrap();
    assert!(jobs(&c).unwrap().is_empty());
    receive(&mut c, "a", &send).unwrap();
    receive(&mut a, "b", &reply).unwrap();
    assert_eq!(jobs(&a).unwrap(), jobs(&c).unwrap());
    assert_eq!(jobs(&b).unwrap(), jobs(&c).unwrap());
    assert_eq!(jobs(&a).unwrap()[0].answer.as_deref(), Some("ready"));
}
#[test]
fn bad_batch_rolls_back_and_retries_in_order() {
    let (mut a, mut b) = (db(), db());
    for _ in 0..12 {
        submit(&mut a, "a", "b", "job", 1).unwrap();
    }
    let mut events = batch(&a, "a", 0).unwrap();
    assert!(receive(&mut b, "other", &events).is_err());
    events.remove(1);
    assert!(receive(&mut b, "a", &events).is_err());
    assert_eq!(cursor(&b, "a").unwrap(), 0);
    for _ in 0..2 {
        let page = batch(&a, "a", cursor(&b, "a").unwrap()).unwrap();
        receive(&mut b, "a", &page).unwrap();
    }
    assert_eq!(jobs(&a).unwrap(), jobs(&b).unwrap());
}
#[test]
fn owner_first_and_only_verified_fast_copies() {
    let mut v = View::default();
    let rule = Project {
        owner: "b".into(),
        tools: vec!["cargo".into()],
        bytes: Some(501),
        copies: BTreeMap::from([(
            "c".into(),
            CopyProof {
                bytes_per_second: 100,
                verified_until_ms: 999,
            },
        )]),
    };
    v.policy.projects.insert("demo".into(), rule);
    let mut n = Node {
        seen: 10,
        profile: Profile {
            desktop: Some(true),
            ..Default::default()
        },
        ack: 0,
    };
    v.nodes.insert("c".into(), n.clone());
    assert_eq!(v.route("demo", "a", 20).unwrap(), "b");
    v.policy.projects.get_mut("demo").unwrap().bytes = Some(500);
    assert_eq!(v.route("demo", "a", 20).unwrap(), "b");
    n.profile.tools.insert("cargo".into());
    v.nodes.insert("c".into(), n.clone());
    assert_eq!(v.route("demo", "a", 20).unwrap(), "c");
    assert_eq!(v.route("demo", "a", 1000).unwrap(), "b");
    v.nodes.insert("b".into(), n);
    assert_eq!(v.route("demo", "a", 20).unwrap(), "b");
}
#[test]
fn any_live_pc_can_lead_and_recovery_resumes() {
    let mut db = db();
    submit(&mut db, "d", "a", "work on app", 1).unwrap();
    let mut v = View {
        jobs: jobs(&db).unwrap(),
        ..Default::default()
    };
    for pc in ["a", "b", "c", "d", "e"] {
        v.nodes.insert(
            pc.into(),
            Node {
                seen: 10,
                profile: Profile {
                    desktop: Some(true),
                    ..Default::default()
                },
                ack: 0,
            },
        );
    }
    assert_eq!(v.leader(20).unwrap(), "a");
    v.nodes.get_mut("e").unwrap().seen = 20000;
    assert_eq!(v.leader(20001).unwrap(), "e");
    assert_eq!(v.status(&v.jobs[0], 20001), "Paused · PC unreachable");
    v.nodes.get_mut("a").unwrap().seen = 20001;
    assert_eq!(v.status(&v.jobs[0], 20002), "Needs you");
    v.nodes.get_mut("a").unwrap().profile.desktop = Some(false);
    assert_eq!(v.status(&v.jobs[0], 20002), "Paused · Freebuff closed");
}
