//! Two copies of this test communicate through the real signed fleet server.
//! Only run with a new, private home. No discovery, UI, provider or wake configuration.
use super::*;
use crate::control::{Control, RoutePeer, Routes};
use serde_json::json;
use std::{
    io::{self, BufRead, Write},
    net::TcpListener,
    time::Duration,
};

#[test]
#[ignore = "paired process test, run through scripts/fleet-live.py"]
fn node() {
    let dir = home();
    assert_eq!(dir.file_name().unwrap(), "isolated-fleet-probe");
    assert!(dir.join("probe-marker").is_file());
    let mut lines = io::stdin().lock().lines();
    let line = lines.next().unwrap().unwrap();
    let (local, peer, port, remote, key): (String, String, u16, u16, String) =
        serde_json::from_str(&line).unwrap();
    let peers = BTreeSet::from([peer.clone()]);
    crate::peers::save_peers(&[crate::peers::Peer {
        name: peer.clone(),
        key_hex: key,
        trust: crate::peers::TrustLevel::Control,
        ..Default::default()
    }])
    .unwrap();
    std::fs::write(
        dir.join("fleet-core.json"),
        json!({"peers":peers}).to_string(),
    )
    .unwrap();
    let ctl = Control::start();
    ctl.set_routes(Routes {
        pc_name: local.clone(),
        sharing: true,
        local_ip: "127.0.0.1".into(),
        fleet_port: port,
        peers: vec![RoutePeer {
            name: peer.clone(),
            addr: format!("127.0.0.1:{remote}"),
            ok: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let _server = crate::fleet::FleetServer::serve(listener, Some(ctl.clone())).unwrap();
    std::thread::spawn(move || {
        loop {
            tick(&ctl, true, crate::util::now_ms());
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    let emit = |v: serde_json::Value| {
        println!("PROBE {v}");
        io::stdout().flush().unwrap();
    };
    emit(json!({"ready":local,"os":std::env::consts::OS,"host":crate::config::hostname()}));
    for line in lines {
        let args: Vec<String> = serde_json::from_str(&line.unwrap()).unwrap();
        match args[0].as_str() {
            "exit" => break,
            "pc" => emit(json!({"id":commands::queue(&args[1..].join(" ")).unwrap()})),
            "result" => {
                let v = view();
                emit(
                    json!({"answer":v.jobs.iter().find(|j|j.request.id==args[1]).and_then(|j|j.answer.clone())}),
                )
            }
            "pending" => emit(json!(
                needs(crate::util::now_ms())
                    .into_iter()
                    .map(|i| i.id)
                    .collect::<Vec<_>>()
            )),
            "finish" => emit(json!({"ok":answer(&args[1],"Confirmed").is_ok()})),
            "state" => {
                let now = crate::util::now_ms();
                let v = view();
                let n = v.nodes.get(&peer);
                emit(
                    json!({"leader":v.leader(now),"seen":n.map(|p|p.seen),"alive":n.is_some_and(|p|p.alive(now)),"error":v.error,"jobs":v.jobs.len()}),
                );
            }
            _ => emit(talk::run(&mut database().unwrap(), &local, &peers, &args).unwrap()),
        }
    }
}
