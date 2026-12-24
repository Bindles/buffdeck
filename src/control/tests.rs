use super::*;

/// Serializes tests that change `BUFFDECK_HOME` (shared with mail tests).
fn lock_env() -> std::sync::MutexGuard<'static, ()> {
    crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn acc(slot: usize, name: &str, live: bool, working: bool) -> RouteAccount {
    RouteAccount {
        slot,
        name: name.into(),
        logged_in: true,
        live,
        cwd: format!("/home/u/{}", name.to_lowercase()),
        working,
        tokens_today: 0,
    }
}

fn test_routes() -> Routes {
    Routes {
        pc_name: "pc-a".into(),
        hostname: "host-a".into(),
        accounts: vec![
            acc(0, "Alpha", true, false),
            acc(1, "Beta", true, false),
            acc(2, "Gamma", false, false),
        ],
        ..Default::default()
    }
}

const TEST_PEER_KEY: [u8; 32] = [9u8; 32];

fn save_test_peer(name: &str, key: &[u8; 32]) {
    let mut list = peers::load_peers();
    peers::upsert_peer(
        &mut list,
        peers::Peer {
            name: name.to_string(),
            key_hex: peers::key_to_hex(key),
            trust: peers::TrustLevel::Agent,
            paired_at: 1,
            ..Default::default()
        },
    );
    peers::save_peers(&list).unwrap();
}

fn signed_headers(
    peer: &str,
    key: &[u8; 32],
    method: &str,
    path: &str,
    ts: i64,
    nonce: &str,
    body: &str,
) -> HashMap<String, String> {
    let sig = peers::sign(key, method, path, ts, nonce, body.as_bytes());
    let mut h = HashMap::new();
    h.insert("x-buffdeck-peer".into(), peer.to_string());
    h.insert("x-buffdeck-ts".into(), ts.to_string());
    h.insert("x-buffdeck-nonce".into(), nonce.to_string());
    h.insert("x-buffdeck-sig".into(), sig);
    h
}

/// Check that a captured loopback POST carries a valid signature from `peer`
/// with `key`, and no old shared-key header.
fn captured_signed_ok(req: &HttpRequest, peer: &str, key: &[u8; 32]) -> bool {
    if req.headers.contains_key("x-buffdeck-key") {
        return false;
    }
    if req.headers.get("x-buffdeck-peer").map(|s| s.as_str()) != Some(peer) {
        return false;
    }
    let ts = req
        .headers
        .get("x-buffdeck-ts")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let nonce = req
        .headers
        .get("x-buffdeck-nonce")
        .map(|s| s.as_str())
        .unwrap_or("");
    let sig = req
        .headers
        .get("x-buffdeck-sig")
        .map(|s| s.as_str())
        .unwrap_or("");
    let mut cache = peers::NonceCache::new();
    peers::verify_request(
        key,
        &req.method,
        &req.path,
        ts,
        nonce,
        req.body.as_bytes(),
        sig,
        ts,
        &mut cache,
    )
    .is_ok()
}

fn wait_injection(ctl: &Control) -> Injection {
    for _ in 0..200 {
        if let Some(first) = ctl.take_injections().into_iter().next() {
            return first;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("no injection arrived");
}

/// Collect at least `want` injections (waiting up to 2 s), keeping the order.
fn drain_injections(ctl: &Control, want: usize) -> Vec<Injection> {
    let mut out: Vec<Injection> = Vec::new();
    for _ in 0..200 {
        out.extend(ctl.take_injections());
        if out.len() >= want {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    out
}

fn id_from(text: &str) -> String {
    text.split('#')
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .unwrap_or("")
        .to_string()
}

#[test]
fn sender_context_cache_and_threads_arc() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_perf_test_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    // SAFETY: serialized by TEST_ENV_LOCK.
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());

    // Same sender context: stored strings must not be rebuilt.
    ctl.set_sender_context(0, "Title", "Prompt", "Reply", "/work");
    let before = {
        let g = ctl.inner.lock().unwrap();
        g.sender_ctx[0].title.as_ptr()
    };
    ctl.set_sender_context(0, "Title", "Prompt", "Reply", "/work");
    let after = {
        let g = ctl.inner.lock().unwrap();
        g.sender_ctx[0].title.as_ptr()
    };
    assert_eq!(before, after, "unchanged sender context is left in place");
    let long = "\u{e9}".repeat(250);
    ctl.set_sender_context(0, &long, "Prompt", "Reply", "/work");
    {
        let g = ctl.inner.lock().unwrap();
        assert_eq!(g.sender_ctx[0].title.chars().count(), 200);
    }
    ctl.set_default_sender_context("T", "P", "R", "/c");
    let d1 = {
        let g = ctl.inner.lock().unwrap();
        (
            g.last_sender_ctx.title.as_ptr(),
            g.last_sender_ctx.title.clone(),
        )
    };
    ctl.set_default_sender_context("T", "P", "R", "/c");
    let d2 = {
        let g = ctl.inner.lock().unwrap();
        (
            g.last_sender_ctx.title.as_ptr(),
            g.last_sender_ctx.title.clone(),
        )
    };
    assert_eq!(d1, d2, "unchanged default sender context is left in place");

    // Thread list cache: same Arc while the revision is unchanged, new Arc
    // after a message changes it.
    let a = ctl.threads_arc();
    let b = ctl.threads_arc();
    assert!(
        Arc::ptr_eq(&a, &b),
        "unchanged threads reuse the cached Arc"
    );
    let r = ctl.handle_send_ext(
        "a2",
        "cache test prompt",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &SendOptions::default(),
    );
    assert_eq!(r["ok"], true);
    let c = ctl.threads_arc();
    assert!(
        !Arc::ptr_eq(&a, &c),
        "new message invalidates the thread cache"
    );
    assert!(
        c.iter()
            .any(|t| t.entries.iter().any(|e| e.text == "cache test prompt"))
    );
    let id = r["id"].as_str().unwrap_or("").to_string();
    assert_eq!(ctl.handle_cancel(&id)["ok"], true);
    let d = ctl.threads_arc();
    assert!(!Arc::ptr_eq(&c, &d), "cancel invalidates the thread cache");
    assert!(d.iter().any(|t| t.state == threads::ThreadState::Dropped));
    let _ = ctl.take_injections();
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn local_routing_and_auto_reply() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_test_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-B", &TEST_PEER_KEY);
    save_test_peer("PC-Z", &TEST_PEER_KEY);
    ctl.set_routes(test_routes());

    // 1) ask from slot 0 to idle a2: auto-reply when slot 1 finishes its turn.
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("a2", "first task", Some(0), true, 4000));
    let inj = wait_injection(&ctl);
    assert_eq!(inj.slot, 1);
    assert!(inj.text.contains("from pc-a/Alpha/a1"));
    assert!(inj.text.contains("first task"));
    assert!(inj.text.contains("buffdeck-msg reply"));
    let first_id = id_from(&inj.text);
    // While it is unanswered the message is visible as waiting.
    let (pending, dropped) = ctl.message_rows();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, first_id);
    assert_eq!(pending[0].from, "pc-a/Alpha/a1");
    assert_eq!(pending[0].target, "a2");
    assert_eq!(pending[0].preview, "first task");
    assert_eq!(pending[0].state, MsgState::Waiting);
    assert!(pending[0].note.contains("auto-reply"));
    assert!(dropped.is_empty());
    // A turn for an older task must not answer the message.
    assert!(!ctl.finish_turn(1, "old answer", "some earlier prompt"));
    assert!(ctl.finish_turn(
        1,
        "first answer",
        &format!("[BuffDeck msg #{} from pc-a/Alpha/a1] first task", first_id)
    ));
    let resp = h.join().unwrap();
    assert_eq!(resp["reply"], "first answer");
    assert_eq!(resp["auto"], true);
    let (pending, _) = ctl.message_rows();
    assert!(
        pending.is_empty(),
        "an answered message leaves the pending list"
    );

    // 2) ask to a busy a2 (working): the message waits in the queue. When the turn
    //    for the message ends, the last answer comes back automatically; a turn for
    //    an older task does not.
    let mut routes = test_routes();
    routes.accounts[1].working = true;
    ctl.set_routes(routes);
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("a2", "second task", Some(0), true, 4000));
    let inj = wait_injection(&ctl);
    let id = id_from(&inj.text);
    assert!(inj.text.contains("second task"));
    let (pending, _) = ctl.message_rows();
    let row = pending
        .iter()
        .find(|row| row.id == id)
        .expect("pending row");
    assert!(row.note.contains("queued"), "note is {}", row.note);
    assert!(!ctl.finish_turn(1, "old busy answer", "some earlier prompt"));
    assert!(ctl.finish_turn(1, "second answer", &inj.text));
    let resp = h.join().unwrap();
    assert_eq!(resp["reply"], "second answer");
    assert_eq!(resp["auto"], true);
    // 2b) an explicit reply still works for a busy target.
    let mut routes = test_routes();
    routes.accounts[1].working = true;
    ctl.set_routes(routes);
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("a2", "explicit task", Some(0), true, 4000));
    let inj = wait_injection(&ctl);
    let id = id_from(&inj.text);
    let r = ctl.handle_local_reply(&id, "explicit answer", Some(1));
    assert_eq!(r["ok"], true);
    let resp = h.join().unwrap();
    assert_eq!(resp["reply"], "explicit answer");
    assert_eq!(resp["auto"], false);
    ctl.set_routes(test_routes());

    // 3) target by project folder name (a2 cwd is /home/u/beta).
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("beta", "third task", Some(0), false, 0));
    let resp = h.join().unwrap();
    assert_eq!(resp["ok"], true);
    assert_eq!(resp["target"], "a2");
    let inj = wait_injection(&ctl);
    assert_eq!(inj.slot, 1);
    let id3 = id_from(&inj.text);
    // Reply is queued into the sender slot (1) because it asked from slot 0 with send.
    let r = ctl.handle_local_reply(&id3, "third answer", Some(1));
    assert_eq!(r["ok"], true);
    let inj = wait_injection(&ctl);
    assert_eq!(inj.slot, 0);
    assert!(inj.text.contains("third answer"));
    assert!(inj.text.contains("pc-a/Beta/a2"));

    // 4) target errors.
    let r = ctl.handle_send("nope", "x", None, false, 0);
    assert_eq!(r["ok"], false);
    let r = ctl.handle_send("a4", "x", None, false, 0);
    assert_eq!(r["ok"], false);
    let r = ctl.handle_send("PC-B/a1", "x", None, false, 0);
    assert_eq!(r["ok"], false);

    // 5) Message from another PC: the prompt carries one PC prefix, and the reply is
    //    forwarded back to the sender's reply_url.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    ctl.set_routes(test_routes());
    let body = json!({
        "id": "r1",
        "slot": 0,
        "text": "remote task",
        "from_label": "Beta/a1",
        "from_pc": "PC-B",
        "reply_url": format!("http://127.0.0.1:{}", port),
    })
    .to_string();
    // An unsigned request is refused; a signed request from a paired peer is accepted.
    let (st, r) = ctl.handle_fleet_post("/msg", &HashMap::new(), &body);
    assert_eq!(st, 403);
    assert_eq!(r["ok"], false);
    let ts = now_ms();
    let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r1", &body);
    let (st, r) = ctl.handle_fleet_post("/msg", &headers, &body);
    assert_eq!(st, 200, "resp is {}", r);
    assert_eq!(r["ok"], true);
    let inj = wait_injection(&ctl);
    assert_eq!(inj.slot, 0);
    assert!(
        inj.text.contains("from PC-B/Beta/a1 —"),
        "prompt is {}",
        inj.text
    );
    assert!(ctl.has_auto_pending(0));
    let id = id_from(&inj.text);
    // A new id is required: "r1" is still pending and duplicate ids are refused.
    let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r2", &body);
    let (st, r) = ctl.handle_fleet_post("/msg", &headers, &body);
    assert_eq!(st, 400);
    assert_eq!(r["ok"], false);
    // A bad reply address is refused.
    let bad = body.replace(
        &format!("http://127.0.0.1:{}", port),
        "http://evil.example/x",
    );
    let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/msg", ts, "n-r3", &bad);
    let (st, r) = ctl.handle_fleet_post("/msg", &headers, &bad);
    assert_eq!(st, 400);
    assert_eq!(r["ok"], false);
    let h = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
        req
    });
    let r = ctl.handle_local_reply(&id, "remote answer", Some(0));
    assert_eq!(r["ok"], true);
    assert_eq!(r["result"], "forwarded");
    let req = h.join().unwrap();
    assert_eq!(req.path, "/msg-reply");
    assert!(
        captured_signed_ok(&req, "pc-a", &TEST_PEER_KEY),
        "forwarded reply must be signed by pc-a: {:?}",
        req.headers
    );
    let v: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(v["text"], "remote answer");
    assert_eq!(v["from"], "pc-a/Alpha/a1");
    assert_eq!(v["id"], id);
    assert!(!ctl.has_auto_pending(0));

    // 6) Pending and dropped message views.
    // 6a) A send waits as pending; when its tab dies before typing, the message is
    //     dropped with the reason and can no longer be answered.
    let mut routes = test_routes();
    routes.peers = vec![RoutePeer {
        addr: "127.0.0.1:1".into(),
        name: "PC-Z".into(),
        hostname: "host-z".into(),
        ok: true,
        accounts: vec![acc(0, "Zed", true, false)],
    }];
    routes.sharing = true;
    routes.fleet_port = 8791;
    routes.local_ip = "127.0.0.1".into();
    ctl.set_routes(routes.clone());
    let r = ctl.handle_send("a2", "unanswered task", None, false, 0);
    assert_eq!(r["ok"], true);
    let id = r["id"].as_str().unwrap().to_string();
    let inj = wait_injection(&ctl);
    assert_eq!(inj.pending_id.as_deref(), Some(id.as_str()));
    assert_eq!(inj.from, "pc-a/shell");
    assert_eq!(inj.target, "a2");
    let (pending, _) = ctl.message_rows();
    let row = pending
        .iter()
        .find(|row| row.id == id)
        .expect("pending row");
    assert_eq!(row.preview, "unanswered task");
    assert_eq!(row.state, MsgState::Waiting);
    assert!(row.note.contains("auto-reply"));
    ctl.drop_injection(&inj, "the tab is not running");
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != id));
    let d = dropped
        .iter()
        .find(|row| row.id == id)
        .expect("dropped row");
    assert_eq!(d.state, MsgState::Dropped);
    assert_eq!(d.note, "the tab is not running");
    assert_eq!(d.from, "pc-a/shell");
    assert_eq!(d.target, "a2");
    assert_eq!(d.preview, "unanswered task");
    let r = ctl.handle_local_reply(&id, "too late", Some(1));
    assert_eq!(r["ok"], false);

    // 6b) A reply that nobody waits for and no agent tab can show is dropped.
    let r = ctl.handle_send("a2", "shell send", None, false, 0);
    assert_eq!(r["ok"], true);
    let id = r["id"].as_str().unwrap().to_string();
    let _ = wait_injection(&ctl);
    let r = ctl.handle_local_reply(&id, "reply to nobody", Some(1));
    assert_eq!(r["ok"], true);
    assert_eq!(r["result"], "no waiting caller");
    let (_, dropped) = ctl.message_rows();
    let d = dropped
        .iter()
        .find(|row| row.preview.contains("reply to nobody"))
        .expect("dropped reply row");
    assert!(d.note.contains("no agent tab"), "note is {}", d.note);
    assert_eq!(d.from, "pc-a/Beta/a2");

    // 6c) A peer that cannot be reached queues the message for a retry.
    let r = ctl.handle_send("PC-Z/a1", "lost task", Some(0), false, 0);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let qid = r["id"].as_str().unwrap().to_string();
    let (pending, dropped) = ctl.message_rows();
    let q = pending
        .iter()
        .find(|row| row.id == qid)
        .expect("queued row");
    assert!(q.queued, "queued flag");
    assert!(
        q.note.starts_with("QUEUED · try 2 · next in"),
        "note is {}",
        q.note
    );
    assert_eq!(q.from, "pc-a/Alpha/a1");
    assert_eq!(q.target, "PC-Z/a1");
    assert!(dropped.iter().all(|row| row.preview != "lost task"));
    let r = ctl.handle_cancel(&qid);
    assert_eq!(r["ok"], true, "cancel is {}", r);
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != qid));
    let d = dropped
        .iter()
        .find(|row| row.id == qid)
        .expect("cancelled queued row");
    assert_eq!(d.note, "cancelled by sender");
    assert_eq!(d.state, MsgState::Dropped);

    // 6d) An unanswered message expires after 30 minutes and shows as dropped.
    routes.peers.clear();
    ctl.set_routes(routes);
    let r = ctl.handle_send("a3", "never answered", Some(0), false, 0);
    assert_eq!(r["ok"], true);
    let id = r["id"].as_str().unwrap().to_string();
    let _ = wait_injection(&ctl);
    {
        let mut g = ctl.inner.lock().unwrap();
        if let Some(p) = g.pending.get_mut(&id) {
            p.delivered_ms -= 31 * 60_000;
        }
    }
    ctl.set_routes(test_routes());
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != id));
    let d = dropped
        .iter()
        .find(|row| row.id == id)
        .expect("expired row");
    assert!(d.note.contains("no reply after 30 minutes"));
    assert_eq!(d.target, "a3");

    // Text for `buffdeck-msg list` shows pending, dropped and recent reply sections.
    let (pending, dropped) = ctl.message_rows();
    let answered = ctl.log_rows();
    let text = messages_text(&pending, &dropped, &answered);
    assert!(text.contains("Pending messages: none"), "text is {}", text);
    assert!(
        text.contains("Dropped messages (4) - not delivered:"),
        "text is {}",
        text
    );
    assert!(text.contains("lost task"));
    assert!(text.contains("cancelled by sender"));
    assert!(text.contains("Recent replies ("), "text is {}", text);
    assert!(text.contains("answered, newest first:"), "text is {}", text);
    assert!(text.contains("third answer"), "text is {}", text);
    let sample = vec![MsgRow {
        id: "m1".into(),
        from: "pc-a/Alpha/a1".into(),
        target: "a2".into(),
        preview: "pending task".into(),
        note: "auto-reply when the turn ends".into(),
        age_ms: 65_000,
        state: MsgState::Waiting,
        auto: true,
        retryable: false,
        queued: false,
        thread_id: "t1-0".into(),
        broadcast_id: String::new(),
        files: 0,
    }];
    let text = messages_text(&sample, &[], &[]);
    assert!(
        text.contains("Pending messages (1) - waiting for a reply:"),
        "text is {}",
        text
    );
    assert!(text.contains("waiting 1m"), "text is {}", text);
    assert!(text.contains("Dropped messages: none"), "text is {}", text);
    assert!(text.contains("Recent replies: none"), "text is {}", text);

    // 6e) An `ask` whose message is dropped wakes with the reason, not pending.
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("a2", "ask drop task", Some(0), true, 5000));
    let inj = wait_injection(&ctl);
    let ask_id = inj.pending_id.clone().expect("pending id");
    ctl.drop_injection(&inj, "the tab is not running");
    let resp = h.join().unwrap();
    assert_eq!(resp["ok"], false, "resp is {}", resp);
    let err = resp["error"].as_str().unwrap_or("");
    assert!(err.contains("was dropped"), "error is {}", err);
    assert!(err.contains("the tab is not running"), "error is {}", err);
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != ask_id));
    assert!(
        dropped
            .iter()
            .any(|row| row.id == ask_id && row.note == "the tab is not running")
    );

    // 6f) This PC tells the sender PC when a message from another PC is dropped.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    ctl.set_routes(test_routes());
    let body = json!({
        "id": "rdrop1",
        "slot": 0,
        "text": "remote task to drop",
        "from_label": "Beta/a1",
        "from_pc": "PC-B",
        "reply_url": format!("http://127.0.0.1:{}", port),
    })
    .to_string();
    let r = ctl.handle_remote_msg(&body);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let inj = wait_injection(&ctl);
    let h = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
        req
    });
    ctl.drop_injection(&inj, "the tab is not running");
    let req = h.join().unwrap();
    assert_eq!(req.path, "/msg-reply");
    assert!(
        captured_signed_ok(&req, "pc-a", &TEST_PEER_KEY),
        "drop notice must be signed by pc-a: {:?}",
        req.headers
    );
    let v: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(v["id"], "rdrop1");
    assert_eq!(v["dropped"], "the tab is not running");
    assert_eq!(v["from"], "pc-a/Alpha/a1");
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != "rdrop1"));
    let d = dropped
        .iter()
        .find(|row| row.id == "rdrop1")
        .expect("dropped remote-in row");
    assert_eq!(d.from, "PC-B/Beta/a1");
    assert_eq!(d.target, "a1");
    assert_eq!(d.note, "the tab is not running");

    // 6g) A waiting ask on this PC gets the drop reason sent by the other PC.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let _req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
    });
    let mut routes = test_routes();
    routes.sharing = true;
    routes.fleet_port = 8791;
    routes.local_ip = "127.0.0.1".into();
    routes.peers = vec![RoutePeer {
        addr: format!("127.0.0.1:{}", port),
        name: "PC-B".into(),
        hostname: "host-b".into(),
        ok: true,
        accounts: vec![acc(0, "Beta", true, false)],
    }];
    ctl.set_routes(routes);
    let c = ctl.clone();
    let h = thread::spawn(move || c.handle_send("PC-B/a1", "remote lost ask", Some(0), true, 5000));
    let mut remote_id = String::new();
    for _ in 0..200 {
        let (pending, _) = ctl.message_rows();
        if let Some(row) = pending.iter().find(|row| row.preview == "remote lost ask") {
            remote_id = row.id.clone();
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!remote_id.is_empty(), "remote pending row did not appear");
    let drop_body = json!({
        "id": remote_id,
        "dropped": "the tab is not running",
        "from": "PC-B/Beta/a1",
    })
    .to_string();
    let r = ctl.handle_remote_reply(&drop_body);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let resp = h.join().unwrap();
    assert_eq!(resp["ok"], false, "resp is {}", resp);
    let err = resp["error"].as_str().unwrap_or("");
    assert!(err.contains("was dropped"), "error is {}", err);
    assert!(
        err.contains("PC-B: the tab is not running"),
        "error is {}",
        err
    );
    peer.join().unwrap();
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != remote_id));
    let d = dropped
        .iter()
        .find(|row| row.id == remote_id)
        .expect("dropped remote-out row");
    assert_eq!(d.from, "pc-a/Alpha/a1");
    assert_eq!(d.target, "PC-B/a1");
    assert_eq!(d.note, "PC-B: the tab is not running");
    assert_eq!(d.state, MsgState::Dropped);

    // 6h) A reply prompt for a sender tab that is gone is recorded as dropped.
    ctl.set_routes(test_routes());
    let r = ctl.handle_send("a2", "needs reply", Some(0), false, 0);
    assert_eq!(r["ok"], true);
    let id = r["id"].as_str().unwrap().to_string();
    let _ = wait_injection(&ctl);
    let r = ctl.handle_local_reply(&id, "the answer", Some(1));
    assert_eq!(r["ok"], true);
    assert_eq!(r["result"], "queued in sender terminal");
    let reply_inj = wait_injection(&ctl);
    assert_eq!(reply_inj.slot, 0);
    assert_eq!(reply_inj.pending_id, None);
    ctl.drop_injection(&reply_inj, "the tab is not running");
    let (_, dropped) = ctl.message_rows();
    let d = dropped
        .iter()
        .find(|row| row.preview == "the answer")
        .expect("dropped reply prompt row");
    assert_eq!(d.id, id);
    assert_eq!(d.from, "pc-a/Beta/a2");
    assert_eq!(d.target, "a1");
    assert_eq!(d.note, "the tab is not running");

    // 7) A busy fleet port: the helper says why SHARE ON LAN could not start.
    let mut routes = test_routes();
    routes.sharing = false;
    routes.share_error = "cannot listen on port 8791: Address already in use".into();
    routes.peers = vec![RoutePeer {
        addr: "127.0.0.1:1".into(),
        name: "PC-Z".into(),
        hostname: "host-z".into(),
        ok: true,
        accounts: vec![acc(0, "Zed", true, false)],
    }];
    ctl.set_routes(routes);
    let r = ctl.handle_send("PC-Z/a1", "x", Some(0), false, 0);
    assert_eq!(r["ok"], false);
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("could not start"), "error is {}", err);
    assert!(err.contains("Address already in use"), "error is {}", err);
    let text = targets_text(&ctl.inner.lock().unwrap().routes);
    assert!(
        text.contains("sharing failed: cannot listen on port 8791"),
        "text is {}",
        text
    );

    // 8) Loop guard, cancel, retry, and the saved message log.
    ctl.set_routes(test_routes());
    // 8a) The loop guard refuses a 9th pending message to the same target.
    let mut ids: Vec<String> = Vec::new();
    for i in 0..MAX_PENDING_PER_TARGET {
        let r = ctl.handle_send("a2", &format!("flood {}", i), Some(0), false, 0);
        assert_eq!(r["ok"], true, "send {} is {}", i, r);
        ids.push(r["id"].as_str().unwrap().to_string());
        let _ = wait_injection(&ctl);
    }
    let r = ctl.handle_send("a2", "flood overflow", Some(0), false, 0);
    assert_eq!(r["ok"], false);
    let err = r["error"].as_str().unwrap_or("");
    assert!(
        err.contains("too many pending messages to a2"),
        "error is {}",
        err
    );
    // 8b) Cancel stops waiting and drops the message; a slot is free again.
    let first = ids[0].clone();
    let r = ctl.handle_cancel(&first);
    assert_eq!(r["ok"], true, "cancel is {}", r);
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != first));
    let d = dropped
        .iter()
        .find(|row| row.id == first)
        .expect("cancelled row");
    assert_eq!(d.note, "cancelled by sender");
    let r = ctl.handle_cancel(&first);
    assert_eq!(r["ok"], false);
    let r = ctl.handle_send("a2", "after cancel", Some(0), false, 0);
    assert_eq!(r["ok"], true, "send after cancel is {}", r);
    let after_id = r["id"].as_str().unwrap().to_string();
    let _ = wait_injection(&ctl);
    for id in ids.iter().skip(1) {
        let _ = ctl.handle_cancel(id);
    }
    let _ = ctl.handle_cancel(&after_id);
    // 8c) Retry sends a dropped message again with a new id and the same text.
    let r = ctl.handle_send("a2", "retry me", Some(0), false, 0);
    assert_eq!(r["ok"], true);
    let old_id = r["id"].as_str().unwrap().to_string();
    let inj = wait_injection(&ctl);
    ctl.drop_injection(&inj, "the tab is not running");
    let r = ctl.handle_retry(&old_id);
    assert_eq!(r["ok"], true, "retry is {}", r);
    let new_id = r["id"].as_str().unwrap().to_string();
    assert_ne!(new_id, old_id);
    assert_eq!(r["target"], "a2");
    let inj = wait_injection(&ctl);
    assert!(inj.text.contains("retry me"));
    assert_eq!(inj.pending_id.as_deref(), Some(new_id.as_str()));
    let r = ctl.handle_retry(&new_id);
    assert_eq!(r["ok"], false, "a waiting message cannot be retried");
    let r = ctl.handle_local_reply(&new_id, "retried answer", Some(1));
    assert_eq!(r["ok"], true);
    let _ = wait_injection(&ctl); // reply prompt for the sender slot
    let r = ctl.handle_retry(&new_id);
    assert_eq!(r["ok"], false, "an answered message cannot be retried");
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("was answered"), "error is {}", err);
    let r = ctl.handle_retry("nope");
    assert_eq!(r["ok"], false);
    // The retried entry is gone from the dropped list and cannot be sent twice.
    let (_, dropped) = ctl.message_rows();
    assert!(dropped.iter().all(|row| row.id != old_id));
    let r = ctl.handle_retry(&old_id);
    assert_eq!(r["ok"], false, "a retried entry cannot be retried again");
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("was retried"), "error is {}", err);
    // A dropped reply without saved text is not retryable and says why.
    {
        let Ok(mut g) = ctl.inner.lock() else {
            panic!("state error");
        };
        g.push_dropped(Dropped::bare(
            "replydrop-1",
            "pc-a/Alpha/a1",
            "a2",
            "reply text",
            "the sender did not wait and has no agent tab to show the reply",
            now_ms(),
        ));
    }
    let (_, dropped) = ctl.message_rows();
    let rd = dropped
        .iter()
        .find(|row| row.id == "replydrop-1")
        .expect("reply drop row");
    assert!(!rd.retryable, "a reply drop has no text to retry");
    let r = ctl.handle_retry("replydrop-1");
    assert_eq!(r["ok"], false);
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("no saved text to retry"), "error is {}", err);
    // A dropped message from another PC cannot be retried here, and says so.
    {
        let Ok(mut g) = ctl.inner.lock() else {
            panic!("state error");
        };
        g.push_dropped(Dropped::new(
            "remotedrop-1",
            "PC-B/Beta/a1",
            "a2",
            "remote task",
            "the tab is not running",
            now_ms(),
            "remote task",
            "",
            None,
            false,
        ));
    }
    let (_, dropped) = ctl.message_rows();
    let rd = dropped
        .iter()
        .find(|row| row.id == "remotedrop-1")
        .expect("remote drop row");
    assert!(!rd.retryable, "a remote drop cannot be retried here");
    let r = ctl.handle_retry("remotedrop-1");
    assert_eq!(r["ok"], false);
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("came from another PC"), "error is {}", err);
    // 8d) The log is saved in messages.json; a restart keeps answered entries and
    //     shows pending messages as dropped instead of losing them.
    let saved = fs::read_to_string(messages_path()).expect("messages.json exists");
    assert!(saved.contains("retried answer"), "saved log is {}", saved);
    assert!(saved.contains("flood 0"), "saved log is {}", saved);
    let r = ctl.handle_send("a2", "left waiting at exit", Some(0), false, 0);
    assert_eq!(r["ok"], true);
    let _ = wait_injection(&ctl);
    let mut restarted = Inner::default();
    load_messages(&mut restarted);
    assert!(restarted.pending.is_empty());
    let now = now_ms();
    let answered = restarted.answered_rows(now);
    assert!(
        answered.iter().any(|row| row.note == "retried answer"),
        "answered rows are {:?}",
        answered.iter().map(|r| &r.note).collect::<Vec<_>>()
    );
    let dropped = restarted.dropped_rows(now);
    // Dropped entries saved before the restart come back (up to the last 20).
    assert!(
        dropped.len() <= MAX_DROPPED,
        "dropped rows: {}",
        dropped.len()
    );
    assert!(
        dropped
            .iter()
            .any(|row| row.preview == "reply text" && row.note.contains("did not wait")),
        "old dropped rows are {:?}",
        dropped
            .iter()
            .map(|r| (&r.preview, &r.note))
            .collect::<Vec<_>>()
    );
    let d = dropped
        .iter()
        .find(|row| row.preview == "left waiting at exit")
        .expect("pending at exit becomes dropped");
    assert!(
        d.note.contains("restarted before a reply arrived"),
        "note is {}",
        d.note
    );

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn open_folder_validates_and_queues() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_open_folder_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let dir_path = home.join("proj one");
    fs::create_dir_all(&dir_path).unwrap();
    let dir = dir_path.to_string_lossy().into_owned();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };

    let home_path = home.as_path();
    assert_eq!(open_folder_path_in("", Some(home_path)), None);
    assert_eq!(open_folder_path_in("relative/dir", Some(home_path)), None);
    assert_eq!(
        open_folder_path_in(&home.join("missing").to_string_lossy(), Some(home_path)),
        None
    );
    assert_eq!(
        open_folder_path_in(&dir, Some(home_path)).as_deref(),
        Some(dir.as_str())
    );
    assert_eq!(
        open_folder_path_in("~/proj one", Some(home_path)).as_deref(),
        Some(dir.as_str())
    );

    let ctl = Control::start();
    let bad = ctl.request_open_folder("");
    assert_eq!(bad["ok"], false);
    assert!(ctl.take_open_folders().is_empty());

    let ok = ctl.request_open_folder(&format!("  {}  ", dir));
    assert_eq!(ok["ok"], true);
    assert_eq!(ok["folder"], dir.as_str());
    assert_eq!(ctl.take_open_folders(), vec![dir.clone()]);
    assert!(ctl.take_open_folders().is_empty(), "queue is drained once");

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn new_project_creates_structure_map_and_queues_open() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_new_project_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let root = home.join("projects");
    fs::create_dir_all(&root).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
    let ctl = Control::start();

    let bad = new_project_response(&ctl, &root, ".hidden", "", false);
    assert_eq!(bad["ok"], false);
    assert!(
        bad["error"].as_str().unwrap_or("").contains("dot"),
        "{}",
        bad
    );
    assert!(!root.join(".hidden").exists());
    assert!(ctl.take_open_folders().is_empty());

    // Default: simple project. The folder is the project (empty folder +
    // one map entry), with the preflight checks in the response.
    let ok = new_project_response(&ctl, &root, " demo ", "note taking app", false);
    assert_eq!(ok["ok"], true, "{ok}");
    let path = root.join("demo");
    assert_eq!(ok["path"], path.to_string_lossy().as_ref());
    assert_eq!(ok["queued"], true);
    assert_eq!(ok["simple"], true);
    assert_eq!(ok["checks"]["valid"], true);
    assert!(ok["checks"]["machine"]["label"].is_string());
    assert!(path.is_dir());
    assert_eq!(
        fs::read_dir(&path).unwrap().count(),
        0,
        "simple folder is empty"
    );
    let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
    assert!(map.contains("\"name\": \"demo\""), "{map}");
    assert_eq!(
        ctl.take_open_folders(),
        vec![path.to_string_lossy().to_string()]
    );
    assert!(ctl.take_open_folders().is_empty(), "queue is drained once");

    let dup = new_project_response(&ctl, &root, "demo", "", false);
    assert_eq!(dup["ok"], false);
    assert!(
        dup["error"]
            .as_str()
            .unwrap_or("")
            .contains("already exists"),
        "{dup}"
    );

    // Full mode keeps the old ProjMap structure (README/AGENTS/TODO + git + id).
    let full = new_project_response(&ctl, &root, "fullproj", "", true);
    assert_eq!(full["ok"], true, "{full}");
    assert_eq!(full["simple"], false);
    let full_path = root.join("fullproj");
    assert!(full_path.join("README.md").is_file());
    assert!(full_path.join("AGENTS.md").is_file());
    assert!(full_path.join("TODO.md").is_file());
    assert!(full_path.join(".freebuff").join("project-id").is_file());
    assert_eq!(
        ctl.take_open_folders(),
        vec![full_path.to_string_lossy().to_string()]
    );

    // Check-only route: 200 with valid:false for a bad name, nothing created.
    let (status, check) = project_check_response(&root, ".bad", "idea");
    assert_eq!(status, 200);
    assert_eq!(check["ok"], true);
    assert_eq!(check["valid"], false);
    assert!(check["error"].as_str().unwrap_or("").contains("dot"));
    let (status, missing) = project_check_response(&root, "  ", "idea");
    assert_eq!(status, 400);
    assert_eq!(missing["ok"], false);
    let (status, ok_check) = project_check_response(&root, "fresh", "windows powershell tool");
    assert_eq!(status, 200);
    assert_eq!(ok_check["valid"], true);
    assert_eq!(ok_check["machine"]["fit"], "windows");

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn clean_shutdown_settles_pending_messages() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_shutdown_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());

    let r = ctl.handle_send("a2", "waiting at clean exit", Some(0), false, 0);
    assert_eq!(r["ok"], true);
    let inj = wait_injection(&ctl);
    assert_eq!(inj.slot, 1);
    let (pending, _) = ctl.message_rows();
    assert_eq!(pending.len(), 1);

    let reason = "BuffDeck closed before a reply arrived";
    ctl.settle_on_shutdown(reason);
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.is_empty(), "pending rows left: {}", pending.len());
    let d = dropped
        .iter()
        .find(|row| row.preview == "waiting at clean exit")
        .expect("settled message becomes dropped");
    assert!(
        d.note.contains("closed before a reply arrived"),
        "note is {}",
        d.note
    );

    // messages.json has no pending rows and keeps the dropped entry.
    let saved = fs::read_to_string(messages_path()).expect("messages.json exists");
    let v: Value = serde_json::from_str(&saved).expect("messages.json parses");
    assert!(
        v["pending"]
            .as_array()
            .map(|a| a.is_empty())
            .unwrap_or(true),
        "pending saved: {}",
        saved
    );
    assert!(saved.contains(reason), "saved log: {}", saved);

    // The next start loads the dropped entry and adds no new dropped rows.
    let mut restarted = Inner::default();
    load_messages(&mut restarted);
    assert!(restarted.pending.is_empty());
    let now = now_ms();
    let rows = restarted.dropped_rows(now);
    assert!(
        rows.iter().any(|row| row.preview == "waiting at clean exit"
            && row.note.contains("closed before a reply arrived")),
        "dropped rows after reload are {:?}",
        rows.iter()
            .map(|r| (&r.preview, &r.note))
            .collect::<Vec<_>>()
    );
    let after = fs::read_to_string(messages_path()).unwrap();
    assert_eq!(
        saved.matches("waiting at clean exit").count(),
        after.matches("waiting at clean exit").count(),
        "reload must not duplicate the dropped entry"
    );

    // The dropped message added one line to the log file.
    let log_text = fs::read_to_string(format!("{}/logs/buffdeck.log", home)).unwrap_or_default();
    assert!(
        log_text.contains("dropped message #") && log_text.contains(reason),
        "drop must be logged, got: {}",
        log_text
    );

    // remove_ctl_env removes the helper file written by Control::start.
    assert!(ctl_env_path().exists());
    remove_ctl_env();
    assert!(!ctl_env_path().exists());

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn inject_ready_rules() {
    // A fresh tab must settle, even when the model line is already drawn.
    assert_eq!(inject_ready(1500, false, true, 100), InjectWait::NotYet);
    assert_eq!(
        inject_ready(TAB_SETTLE_MS - 1, false, true, 100),
        InjectWait::NotYet
    );
    // A login screen always stops the prompt.
    assert_eq!(
        inject_ready(TAB_SETTLE_MS + 50, true, true, 100),
        InjectWait::GiveUp
    );
    // After settling, real UI means ready; no UI means wait.
    assert_eq!(
        inject_ready(TAB_SETTLE_MS, false, true, 100),
        InjectWait::Ready
    );
    assert_eq!(
        inject_ready(TAB_SETTLE_MS, false, false, 100),
        InjectWait::NotYet
    );
    // Without real UI, a long quiet tab still counts ready.
    assert_eq!(
        inject_ready(
            READY_SILENCE_AFTER_MS + 1,
            false,
            false,
            READY_SILENCE_MS + 1
        ),
        InjectWait::Ready
    );
    assert_eq!(
        inject_ready(READY_SILENCE_AFTER_MS + 1, false, false, READY_SILENCE_MS),
        InjectWait::NotYet
    );
    // A tab that never shows a prompt is dropped after the limit.
    assert_eq!(
        inject_ready(READY_WAIT_MAX_MS + 1, false, false, 10),
        InjectWait::GiveUp
    );
    assert_eq!(
        inject_ready(READY_WAIT_MAX_MS + 1, false, true, 10),
        InjectWait::Ready
    );
}

#[test]
fn delivery_decisions_cover_gap_and_grace() {
    let ready = |since_last: i64| TabPhase::Live {
        age_ms: TAB_SETTLE_MS,
        login_screen: false,
        has_ui: true,
        silent_for_ms: 100,
        since_last_inject_ms: since_last,
    };
    // Ready and past the per-tab gap: type now.
    assert_eq!(delivery_action(ready(INJECT_GAP_MS)), InjectAction::Send);
    assert_eq!(delivery_action(ready(60_000)), InjectAction::Send);
    // Ready but inside the 0.5 s gap: wait.
    assert_eq!(
        delivery_action(ready(INJECT_GAP_MS - 1)),
        InjectAction::Wait
    );
    // Login screen drops with the not-ready reason.
    assert_eq!(
        delivery_action(TabPhase::Live {
            age_ms: TAB_SETTLE_MS + 10,
            login_screen: true,
            has_ui: true,
            silent_for_ms: 10,
            since_last_inject_ms: 60_000,
        }),
        InjectAction::Drop(DROP_TAB_NOT_READY)
    );
    // Not ready yet waits; never ready in time drops.
    assert_eq!(
        delivery_action(TabPhase::Live {
            age_ms: TAB_SETTLE_MS,
            login_screen: false,
            has_ui: false,
            silent_for_ms: 10,
            since_last_inject_ms: 60_000,
        }),
        InjectAction::Wait
    );
    assert_eq!(
        delivery_action(TabPhase::Live {
            age_ms: READY_WAIT_MAX_MS + 1,
            login_screen: false,
            has_ui: false,
            silent_for_ms: 10,
            since_last_inject_ms: 60_000,
        }),
        InjectAction::Drop(DROP_TAB_NOT_READY)
    );
    // Missing tab: wait, then drop "the tab did not start".
    assert_eq!(
        delivery_action(TabPhase::Missing {
            wait_ms: TAB_START_GRACE_MS
        }),
        InjectAction::Wait
    );
    assert_eq!(
        delivery_action(TabPhase::Missing {
            wait_ms: TAB_START_GRACE_MS + 1
        }),
        InjectAction::Drop(DROP_NO_TAB_STARTED)
    );
    // Dead tab: wait, then drop "the tab is not running".
    assert_eq!(
        delivery_action(TabPhase::Dead {
            age_ms: DEAD_TAB_GRACE_MS
        }),
        InjectAction::Wait
    );
    assert_eq!(
        delivery_action(TabPhase::Dead {
            age_ms: DEAD_TAB_GRACE_MS + 1
        }),
        InjectAction::Drop(DROP_TAB_NOT_RUNNING)
    );
    // No live state yet: wait without dropping.
    assert_eq!(delivery_action(TabPhase::Unknown), InjectAction::Wait);
}

#[test]
fn old_messages_json_loads_with_typed_log_states() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_legacy_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    fs::create_dir_all(&home).unwrap();
    // Exact old-format file: string states, one pending row from a crashed run.
    fs::write(
            messages_path(),
            r#"{
  "log": [
    {"id":"a1","from":"pc-a/Alpha/a1","target":"a2","preview":"done task","state":"answered","note":"the reply","at":1000,"auto":true,"text":"done task","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"d1","from":"pc-a/Alpha/a1","target":"a2","preview":"lost task","state":"dropped","note":"the tab is not running","at":2000,"auto":false,"text":"lost task","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"r1","from":"pc-a/Alpha/a1","target":"a2","preview":"again","state":"retried","note":"retried as #n1","at":3000,"auto":false,"text":"again","target_raw":"a2","from_slot":0,"local_origin":true},
    {"id":"u1","from":"pc-a/Alpha/a1","target":"a2","preview":"odd state","state":"weird","note":"","at":3500,"auto":false,"text":"odd state","target_raw":"a2","from_slot":0,"local_origin":true}
  ],
  "pending": [
    {"id":"p1","from":"pc-a/shell","target":"a2","preview":"left pending","delivered_ms":4000,"text":"left pending","target_raw":"a2","from_slot":null,"local_origin":false}
  ]
}"#,
        )
        .unwrap();
    let mut g = Inner::default();
    load_messages(&mut g);
    let now = now_ms();
    // Answered and dropped rows load unchanged; the retried row is in neither list.
    let answered = g.answered_rows(now);
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].id, "a1");
    assert!(answered[0].auto);
    let dropped = g.dropped_rows(now);
    let d = dropped
        .iter()
        .find(|r| r.id == "d1")
        .expect("saved drop row");
    assert_eq!(d.note, "the tab is not running");
    assert!(d.retryable);
    // The pending row of the crashed run became dropped with the restart reason.
    let p = dropped
        .iter()
        .find(|r| r.id == "p1")
        .expect("pending becomes dropped");
    assert_eq!(p.note, "BuffDeck restarted before a reply arrived");
    assert!(
        !dropped.iter().any(|r| r.id == "r1"),
        "a retried row is not dropped"
    );
    assert!(
        g.log
            .iter()
            .any(|e| e.id == "u1" && e.state == LogState::Unknown),
        "an unknown state string must not break loading the log"
    );
    assert!(
        !answered.iter().any(|r| r.id == "u1") && !dropped.iter().any(|r| r.id == "u1"),
        "an unknown state row is shown in no list"
    );
    assert!(answered.iter().all(|r| r.id != "r1"));
    // Typed states are saved back with the same lowercase names.
    let saved: Value = serde_json::from_str(&fs::read_to_string(messages_path()).unwrap()).unwrap();
    let states: Vec<&str> = saved["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["state"].as_str().unwrap_or(""))
        .collect();
    assert!(states.contains(&"answered"), "states are {:?}", states);
    assert!(states.contains(&"dropped"), "states are {:?}", states);
    assert!(states.contains(&"retried"), "states are {:?}", states);
    assert_eq!(
        g.log
            .iter()
            .filter(|e| e.state == LogState::Dropped)
            .count(),
        2
    );
    assert_eq!(
        g.log
            .iter()
            .filter(|e| e.state == LogState::Answered)
            .count(),
        1
    );
    assert_eq!(
        g.log
            .iter()
            .filter(|e| e.state == LogState::Retried)
            .count(),
        1
    );
    let _ = fs::remove_dir_all(&home);
}

fn queue_routes(port: u16) -> Routes {
    let mut routes = test_routes();
    routes.sharing = true;
    routes.fleet_port = 8791;
    routes.local_ip = "127.0.0.1".into();
    routes.peers = vec![RoutePeer {
        addr: format!("127.0.0.1:{}", port),
        name: "PC-Q".into(),
        hostname: "host-q".into(),
        ok: false,
        accounts: vec![acc(0, "Q", true, false)],
    }];
    routes
}

fn closed_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

#[test]
fn queued_message_retries_until_peer_starts() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_queue_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-Q", &TEST_PEER_KEY);
    let port = closed_port();
    ctl.set_routes(queue_routes(port));
    // An offline peer with a known account can be targeted: the message queues.
    let r = ctl.handle_send("PC-Q/a1", "queued task", Some(0), false, 0);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let id = r["id"].as_str().unwrap().to_string();
    let (pending, _) = ctl.message_rows();
    let row = pending.iter().find(|row| row.id == id).expect("queued row");
    assert!(row.queued, "queued flag");
    assert!(row.note.starts_with("QUEUED"), "note is {}", row.note);
    assert_eq!(row.state, MsgState::Waiting);
    assert_eq!(ctl.handle_send_now("nope")["ok"], false);

    // The peer starts; SEND NOW wakes the message without waiting for the backoff.
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
        req
    });
    let r = ctl.handle_send_now(&id);
    assert_eq!(r["ok"], true, "send-now is {}", r);
    let mut sent = false;
    for _ in 0..300 {
        let (pending, _) = ctl.message_rows();
        if pending
            .iter()
            .any(|row| row.id == id && row.note.starts_with("SENT"))
        {
            sent = true;
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(sent, "message did not become SENT after the peer started");
    let req = peer.join().unwrap();
    assert_eq!(req.path, "/msg");
    assert!(req.body.contains("queued task"), "body is {}", req.body);
    // The late answer resolves the queued message.
    let reply = json!({"id": id, "text": "late answer", "from": "PC-Q/Q/a1"}).to_string();
    let r = ctl.handle_remote_reply(&reply);
    assert_eq!(r["ok"], true, "reply is {}", r);
    let (pending, _) = ctl.message_rows();
    assert!(pending.is_empty());
    let answered = ctl.log_rows();
    assert!(
        answered
            .iter()
            .any(|row| row.id == id && row.note == "late answer"),
        "answered rows are {:?}",
        answered
            .iter()
            .map(|r| (&r.id, &r.note))
            .collect::<Vec<_>>()
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn ui_remote_send_defers_and_keeps_thread_and_broadcast() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_uiremote_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-Q", &TEST_PEER_KEY);
    let port = closed_port();
    ctl.set_routes(queue_routes(port));
    // A UI send returns at once (queued) and does not run the first HTTP
    // attempt inline, so the window never waits on a peer.
    let opts = SendOptions {
        broadcast_id: "bui-1".into(),
        ui_origin: true,
        ..Default::default()
    };
    let r = ctl.handle_send_ext(
        "PC-Q/a1",
        "ui remote task",
        None,
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &opts,
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let id = r["id"].as_str().unwrap_or("").to_string();
    let tid = r["thread_id"].as_str().unwrap_or("").to_string();
    assert!(!tid.is_empty(), "resp is {}", r);
    assert_eq!(r["broadcast_id"], "bui-1");
    let (pending, _) = ctl.message_rows();
    let row = pending.iter().find(|row| row.id == id).expect("queued row");
    assert!(row.queued, "queued flag");
    // The deferred first attempt waits for the retry thread, and the retry
    // request carries the thread and broadcast ids so the receiving PC groups
    // the message with the sender's thread.
    let body: Value = {
        let g = ctl.inner.lock().unwrap();
        let p = g.pending.get(&id).expect("pending");
        assert!(
            !p.sending,
            "deferred send must not run the first attempt inline"
        );
        let req = retry_request(&g.routes, p).expect("retry request");
        assert_eq!(req.url, format!("http://127.0.0.1:{}/msg", port));
        serde_json::from_str(&req.body).unwrap()
    };
    assert_eq!(body["id"], id.as_str());
    assert_eq!(body["text"], "ui remote task");
    assert_eq!(body["thread_id"], tid.as_str(), "body is {}", body);
    assert_eq!(body["broadcast_id"], "bui-1", "body is {}", body);
    // A late reply is saved as answered in the same thread, with no dropped
    // "no terminal" row (the message came from the UI).
    let reply = json!({"id": id, "text": "ui remote answer", "from": "PC-Q/Q/a1"}).to_string();
    let r = ctl.handle_remote_reply(&reply);
    assert_eq!(r["ok"], true, "reply is {}", r);
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.is_empty(), "pending is {:?}", pending.len());
    assert!(
        !dropped.iter().any(|d| d.id == id),
        "a ui remote answer made a dropped row"
    );
    let t = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == tid)
        .expect("ui remote thread");
    assert_eq!(t.state, threads::ThreadState::Answered);
    assert_eq!(t.broadcast_id, "bui-1");
    assert!(
        t.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Answer && e.text == "ui remote answer")
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn queued_message_expires_with_deadline_reason() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_expire_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-Q", &TEST_PEER_KEY);
    let port = closed_port();
    ctl.set_routes(queue_routes(port));
    let r = ctl.handle_send_hold("PC-Q/a1", "will expire", Some(0), false, 0, 30 * 60_000);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let id = r["id"].as_str().unwrap().to_string();
    // Move the hold deadline into the past; the next pass expires the message.
    {
        let mut g = ctl.inner.lock().unwrap();
        let p = g.pending.get_mut(&id).expect("pending");
        let d = p.delivery.as_mut().expect("delivery");
        d.hold_until = now_ms() - 1;
    }
    ctl.retry_tick();
    let (pending, dropped) = ctl.message_rows();
    assert!(pending.iter().all(|row| row.id != id));
    let d = dropped
        .iter()
        .find(|row| row.id == id)
        .expect("expired row");
    assert_eq!(d.note, "no answer within 30 minutes");
    assert_eq!(d.state, MsgState::Dropped);
    // The saved log keeps the deadline reason and the expired delivery state.
    let saved = fs::read_to_string(messages_path()).unwrap();
    let v: Value = serde_json::from_str(&saved).unwrap();
    let entry = v["log"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .expect("log entry");
    assert_eq!(entry["state"], "dropped");
    assert_eq!(entry["note"], "no answer within 30 minutes");
    assert_eq!(entry["delivery"]["state"], "expired");
    let text = ctl.targets_with_messages();
    assert!(
        text.contains("no answer within 30 minutes"),
        "list is {}",
        text
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn queued_messages_resume_after_clean_restart() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_resume_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-Q", &TEST_PEER_KEY);
    let port = closed_port();
    ctl.set_routes(queue_routes(port));
    let r = ctl.handle_send_hold("PC-Q/a1", "resume me", Some(0), false, 0, 60 * 60_000);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let keep_id = r["id"].as_str().unwrap().to_string();
    let r = ctl.handle_send_hold("PC-Q/a1", "expire at exit", Some(0), false, 0, 30 * 60_000);
    assert_eq!(r["queued"], true, "resp is {}", r);
    let exp_id = r["id"].as_str().unwrap().to_string();
    {
        let mut g = ctl.inner.lock().unwrap();
        let d = g
            .pending
            .get_mut(&exp_id)
            .unwrap()
            .delivery
            .as_mut()
            .unwrap();
        d.hold_until = now_ms() - 1;
        d.next_attempt_at = now_ms() + 60_000;
    }
    let r = ctl.settle_on_shutdown("BuffDeck closed before a reply arrived");
    assert_eq!(r, 0);
    let (pending, dropped) = ctl.message_rows();
    assert!(
        pending.iter().any(|row| row.id == keep_id && row.queued),
        "queued message with hold time left must stay queued: {:?}",
        pending.iter().map(|r| (&r.id, &r.note)).collect::<Vec<_>>()
    );
    assert!(pending.iter().all(|row| row.id != exp_id));
    let d = dropped
        .iter()
        .find(|row| row.id == exp_id)
        .expect("expired row");
    assert_eq!(d.note, "no answer within 30 minutes");
    // The saved file keeps the queued message in pending for the next start.
    let saved = fs::read_to_string(messages_path()).unwrap();
    let v: Value = serde_json::from_str(&saved).unwrap();
    let saved_pending = v["pending"].as_array().unwrap();
    assert!(saved_pending.iter().any(|p| p["id"] == keep_id));
    assert!(saved_pending.iter().all(|p| p["id"] != exp_id));
    // A restart revives the queued message and retries it.
    let mut restarted = Inner::default();
    load_messages(&mut restarted);
    assert!(
        restarted.pending.contains_key(&keep_id),
        "queued message must resume after a clean restart"
    );
    let rows = restarted.pending_rows(now_ms());
    let row = rows.iter().find(|r| r.id == keep_id).expect("resumed row");
    assert!(row.queued, "resumed row is queued: {}", row.note);
    assert_eq!(row.target, "PC-Q/a1");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn outbound_reply_retries_until_peer_is_back() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_fwd_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let port = closed_port();
    ctl.set_routes(test_routes());
    // A message from another PC whose reply address is closed for now.
    let body = json!({
        "id": "fwd1",
        "slot": 0,
        "text": "remote task",
        "from_label": "Beta/a1",
        "from_pc": "PC-B",
        "reply_url": format!("http://127.0.0.1:{}", port),
    })
    .to_string();
    let r = ctl.handle_remote_msg(&body);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let _ = wait_injection(&ctl);
    let r = ctl.handle_local_reply("fwd1", "remote answer", Some(0));
    assert_eq!(r["result"], "forwarded");
    // First delivery fails: the job waits in the retry queue and is not dropped yet.
    let mut queued = false;
    for _ in 0..200 {
        if !ctl.outbound_retry.lock().unwrap().is_empty() {
            queued = true;
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    assert!(queued, "failed forward must wait for a retry");
    let (_, dropped) = ctl.message_rows();
    assert!(
        dropped.iter().all(|row| row.id != "fwd1"),
        "a forward waiting for a retry must not be dropped yet: {:?}",
        dropped.iter().map(|r| (&r.id, &r.note)).collect::<Vec<_>>()
    );
    // The other PC is back: wake the job and see the reply arrive.
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(&mut s, 200, "application/json", r#"{"ok":true}"#);
        req
    });
    for j in ctl.outbound_retry.lock().unwrap().iter_mut() {
        j.delivery.next_attempt_at = now_ms();
    }
    let req = peer.join().unwrap();
    assert_eq!(req.path, "/msg-reply");
    assert!(req.body.contains("remote answer"), "body is {}", req.body);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn signed_requests_are_verified() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_sign_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-B", &TEST_PEER_KEY);
    ctl.set_routes(test_routes());
    let body = json!({
        "id": "sig1",
        "slot": 0,
        "text": "signed task",
        "from_label": "Beta/a1",
        "from_pc": "PC-B",
        "reply_url": "http://127.0.0.1:1",
    })
    .to_string();
    let now = now_ms();
    let path = "/msg";
    // Valid signature passes.
    let h = signed_headers("PC-B", &TEST_PEER_KEY, "POST", path, now, "nonce-ok", &body);
    let (st, r) = ctl.handle_fleet_post(path, &h, &body);
    assert_eq!(st, 200, "valid signature must pass: {}", r);
    assert_eq!(r["ok"], true);
    let _ = wait_injection(&ctl);
    // Reused nonce: the same valid request again.
    let (st, r) = ctl.handle_fleet_post(path, &h, &body);
    assert_eq!(st, 403);
    assert_eq!(r["error"], "reused nonce");
    // Changed body with the old signature.
    let other_body = body
        .replace("signed task", "changed task")
        .replace("sig1", "sig2");
    let h2 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        path,
        now,
        "nonce-body",
        &body,
    );
    let (st, r) = ctl.handle_fleet_post(path, &h2, &other_body);
    assert_eq!(st, 403);
    assert_eq!(r["error"], "bad signature");
    // Wrong key.
    let wrong_key = [4u8; 32];
    let h3 = signed_headers("PC-B", &wrong_key, "POST", path, now, "nonce-key", &body);
    let (st, r) = ctl.handle_fleet_post(path, &h3, &body);
    assert_eq!(st, 403);
    assert_eq!(r["error"], "bad signature");
    // Stale timestamp (more than 60 s off).
    let old_ts = now - 120_000;
    let h4 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        path,
        old_ts,
        "nonce-old",
        &body,
    );
    let (st, r) = ctl.handle_fleet_post(path, &h4, &body);
    assert_eq!(st, 403);
    assert_eq!(r["error"], "stale timestamp");
    // Missing signature headers.
    let (st, r) = ctl.handle_fleet_post(path, &HashMap::new(), &body);
    assert_eq!(st, 403);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("missing signature")
    );
    // An unpaired host cannot post, even with well-formed headers.
    let h5 = signed_headers("PC-X", &TEST_PEER_KEY, "POST", path, now, "nonce-x", &body);
    let (st, r) = ctl.handle_fleet_post(path, &h5, &body);
    assert_eq!(st, 403);
    assert!(r["error"].as_str().unwrap_or("").contains("unpaired peer"));
    // /msg-reply is signed with the same rules.
    let reply = json!({"id": "sig1", "text": "answer", "from": "PC-B/Beta/a1"}).to_string();
    let h6 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg-reply",
        now,
        "nonce-reply",
        &reply,
    );
    let (st, r) = ctl.handle_fleet_post("/msg-reply", &h6, &reply);
    assert_eq!(st, 200, "signed reply must pass: {}", r);
    // A signature made for /msg cannot be replayed on /msg-reply.
    let h7 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg",
        now,
        "nonce-path",
        &reply,
    );
    let (st, r) = ctl.handle_fleet_post("/msg-reply", &h7, &reply);
    assert_eq!(st, 403);
    assert_eq!(r["error"], "bad signature");
    // Status-only peers may not send messages.
    let mut list = peers::load_peers();
    list[0].trust = peers::TrustLevel::StatusOnly;
    peers::save_peers(&list).unwrap();
    let h8 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        path,
        now,
        "nonce-trust",
        &body,
    );
    let (st, r) = ctl.handle_fleet_post(path, &h8, &body);
    assert_eq!(st, 403);
    assert!(r["error"].as_str().unwrap_or("").contains("status only"));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn pairing_flow_and_wrong_code() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_pair_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    // Start an offer on this PC (pc-a).
    let offer = ctl.handle_pair_show();
    assert_eq!(offer["ok"], true);
    let code = offer["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 6);
    let wrong = if code == "000000" { "000001" } else { "000000" };
    // A wrong code gets 403 and does not consume the offer.
    let bad = json!({"code": wrong, "name": "PC-B"}).to_string();
    let (st, r) = ctl.handle_pair_complete(&bad);
    assert_eq!(st, 403);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("wrong pairing code")
    );
    assert!(
        ctl.current_pairing().is_some(),
        "wrong code must keep the offer"
    );
    assert!(peers::load_peers().is_empty());
    // The right code pairs once and stores PC-B with the derived key.
    let good = json!({"code": code, "name": "PC-B"}).to_string();
    let (st, r) = ctl.handle_pair_complete(&good);
    assert_eq!(st, 200, "resp is {}", r);
    assert_eq!(r["ok"], true);
    assert_eq!(r["name"], "pc-a");
    let secret = peers::key_from_hex(r["secret"].as_str().unwrap()).unwrap();
    let expected = peers::derive_key(&secret, &code);
    let list = peers::load_peers();
    let pb = peers::find_peer(&list, "PC-B").expect("PC-B stored");
    assert_eq!(pb.key_hex, peers::key_to_hex(&expected));
    // The code is one-time: the offer is consumed.
    assert!(ctl.current_pairing().is_none());
    let (st, r) = ctl.handle_pair_complete(&good);
    assert_eq!(st, 403);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("no active pairing offer")
    );

    // Joining another PC over HTTP: fake PC-B's fleet server on loopback.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let offer_b = peers::new_pairing(now_ms());
    let code_b = offer_b.code.clone();
    let secret_b = offer_b.secret;
    let code_b2 = code_b.clone();
    let server = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        let sent: Value = serde_json::from_str(&req.body).unwrap();
        let ok = sent["code"] == code_b2 && sent["name"] == "pc-a";
        let resp = if ok {
            json!({"ok": true, "name": "PC-B", "secret": peers::key_to_hex(&secret_b)}).to_string()
        } else {
            json!({"ok": false, "error": "wrong pairing code"}).to_string()
        };
        write_http(
            &mut s,
            if ok { 200 } else { 403 },
            "application/json",
            &resp,
        );
        req.path
    });
    let mut routes = test_routes();
    routes.peers = vec![RoutePeer {
        addr: format!("127.0.0.1:{}", port),
        name: "PC-B".into(),
        hostname: "host-b".into(),
        ok: true,
        accounts: vec![],
    }];
    ctl.set_routes(routes);
    let r = ctl.pair_with("PC-B", &code_b);
    assert_eq!(r["ok"], true, "pair_with failed: {}", r);
    assert_eq!(r["message"], "paired with PC-B");
    let path = server.join().unwrap();
    assert_eq!(path, "/pair/complete");
    let k2 = peers::derive_key(&secret_b, &code_b);
    let list = peers::load_peers();
    let pb = peers::find_peer(&list, "PC-B").expect("PC-B stored after join");
    assert_eq!(pb.key_hex, peers::key_to_hex(&k2));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn legacy_msg_key_migrates_once_without_key_in_settings() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_migrate_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let mut settings = config::Settings {
        msg_key: "old-shared-secret".into(),
        ..Default::default()
    };
    assert!(migrate_legacy_msg_key(&mut settings));
    assert!(settings.msg_key.is_empty());
    // Saved settings.json has no msg_key key at all.
    let json_text = serde_json::to_string(&settings).unwrap();
    assert!(
        !json_text.contains("msg_key"),
        "settings must omit msg_key: {}",
        json_text
    );
    let list = peers::load_peers();
    let legacy = peers::find_peer(&list, "legacy").expect("legacy peer");
    let expected = peers::legacy_key("old-shared-secret");
    assert_eq!(legacy.key_hex, peers::key_to_hex(&expected));
    assert_eq!(legacy.trust, peers::TrustLevel::Agent);
    // peers.json is private.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(peers::peers_path())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    // A second run keeps one legacy peer.
    settings.msg_key = "old-shared-secret".into();
    assert!(migrate_legacy_msg_key(&mut settings));
    let list = peers::load_peers();
    assert_eq!(
        list.iter()
            .filter(|p| p.name.eq_ignore_ascii_case("legacy"))
            .count(),
        1
    );
    // Empty key: no migration.
    let mut empty = config::Settings::default();
    assert!(!migrate_legacy_msg_key(&mut empty));
    // The log never contains the old key or the derived key.
    if let Ok(text) = fs::read_to_string(crate::log::log_path()) {
        assert!(
            !text.contains("old-shared-secret"),
            "old msg_key leaked to the log"
        );
        assert!(
            !text.contains(&legacy.key_hex),
            "peer key leaked to the log"
        );
    }
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn threads_followups_broadcasts_and_handoff_context() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_threads_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());

    // 1) A new message starts a thread; a follow-up stays in that thread.
    let r = ctl.handle_send_ext(
        "a2",
        "first prompt",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &SendOptions::default(),
    );
    assert_eq!(r["ok"], true);
    let tid = r["thread_id"].as_str().unwrap_or("").to_string();
    assert!(!tid.is_empty());
    let first_id = r["id"].as_str().unwrap_or("").to_string();
    let batch = drain_injections(&ctl, 1);
    let inj = batch.first().expect("first prompt injection");
    assert!(inj.text.contains("first prompt"), "text is {}", inj.text);
    assert!(ctl.finish_turn(1, "first answer", &inj.text));
    // The reply has no waiting caller, so it is typed into the sender tab.
    let batch = drain_injections(&ctl, 1);
    let reply_prompt = batch.first().expect("reply prompt injection");
    assert_eq!(reply_prompt.slot, 0);
    assert!(reply_prompt.text.contains("BuffDeck reply #"));
    assert!(reply_prompt.text.contains("first answer"));
    let t = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == tid)
        .expect("thread after first answer");
    assert_eq!(t.state, threads::ThreadState::Answered);
    assert_eq!(t.message_count, 1);
    assert_eq!(
        t.participants,
        vec!["pc-a/Alpha/a1".to_string(), "a2".to_string()]
    );
    assert!(
        t.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Answer && e.text == "first answer")
    );

    let c = ctl.clone();
    let tid_f = tid.clone();
    let h = thread::spawn(move || {
        c.handle_followup(
            &tid_f,
            "second prompt",
            Some(0),
            true,
            4000,
            mailbox::DEFAULT_HOLD_MS,
            false,
            false,
        )
    });
    let batch = drain_injections(&ctl, 1);
    let inj2 = batch.first().expect("follow-up injection");
    assert!(inj2.text.contains("second prompt"), "text is {}", inj2.text);
    assert!(ctl.finish_turn(1, "second answer", &inj2.text));
    let resp = h.join().unwrap();
    assert_eq!(resp["ok"], true);
    assert_eq!(resp["reply"], "second answer");
    assert_eq!(resp["thread_id"], tid.as_str());

    let t = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == tid)
        .expect("thread after follow-up");
    assert_eq!(t.message_count, 2);
    assert_eq!(t.state, threads::ThreadState::Answered);
    assert_eq!(
        t.entries
            .iter()
            .filter(|e| matches!(
                e.kind,
                threads::EntryKind::Prompt | threads::EntryKind::FollowUp
            ))
            .count(),
        2
    );
    assert!(
        t.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::FollowUp && e.text.contains("second prompt")),
        "second prompt is not marked as a follow-up"
    );
    let text = ctl.thread_text(&tid).expect("thread text");
    assert!(text.contains(&format!("#{}", tid)));
    assert!(text.contains("first prompt"));
    assert!(text.contains("second prompt"));
    assert!(text.contains("second answer"));
    assert!(ctl.thread_text("no-such-thread").is_none());
    let md = ctl.thread_markdown(&tid).expect("thread markdown");
    assert!(md.starts_with(&format!("# Thread {}\n", tid)));
    assert!(md.contains("first answer"));
    assert!(md.contains("second answer"));

    // 2) A follow-up by message id lands in the same thread too.
    let c = ctl.clone();
    let h = thread::spawn(move || {
        c.handle_followup(
            &first_id,
            "third prompt",
            Some(0),
            true,
            4000,
            mailbox::DEFAULT_HOLD_MS,
            false,
            false,
        )
    });
    let batch = drain_injections(&ctl, 1);
    let inj3 = batch.first().expect("follow-up by id injection");
    assert!(inj3.text.contains("third prompt"), "text is {}", inj3.text);
    assert!(ctl.finish_turn(1, "third answer", &inj3.text));
    let resp = h.join().unwrap();
    assert_eq!(resp["ok"], true);
    assert_eq!(resp["thread_id"], tid.as_str());
    assert_eq!(
        ctl.threads()
            .into_iter()
            .find(|t| t.id == tid)
            .unwrap()
            .message_count,
        3
    );

    // 3) Broadcast legs share one broadcast id and keep one thread per target.
    let opts = SendOptions {
        broadcast_id: "btest-1".into(),
        ..Default::default()
    };
    // a2 sends to a1 and a1 sends to a2, like two targets of one team.
    let r1 = ctl.handle_send_ext(
        "a1",
        "broadcast ping",
        Some(1),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &opts,
    );
    let r2 = ctl.handle_send_ext(
        "a2",
        "broadcast ping",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &opts,
    );
    assert_eq!(r1["ok"], true);
    assert_eq!(r2["ok"], true);
    assert_eq!(r1["broadcast_id"], "btest-1");
    assert_eq!(r2["broadcast_id"], "btest-1");
    let btid1 = r1["thread_id"].as_str().unwrap_or("").to_string();
    let btid2 = r2["thread_id"].as_str().unwrap_or("").to_string();
    assert!(!btid1.is_empty() && !btid2.is_empty());
    assert_ne!(btid1, btid2);
    let batch = drain_injections(&ctl, 2);
    assert_eq!(batch.len(), 2, "want two broadcast prompts");
    let i1 = &batch[0];
    let i2 = &batch[1];
    assert!(i1.text.contains("broadcast ping"));
    assert!(i2.text.contains("broadcast ping"));
    assert!(ctl.finish_turn(i1.slot, "target one answered", &i1.text));
    assert!(ctl.finish_turn(i2.slot, "target two answered", &i2.text));
    // Both replies are typed into their sender tabs (no caller waited).
    let batch = drain_injections(&ctl, 2);
    assert_eq!(batch.len(), 2, "want two reply prompts");
    let threads_now = ctl.threads();
    let b1 = threads_now
        .iter()
        .find(|t| t.id == btid1)
        .expect("broadcast thread 1");
    let b2 = threads_now
        .iter()
        .find(|t| t.id == btid2)
        .expect("broadcast thread 2");
    assert_eq!(b1.broadcast_id, "btest-1");
    assert_eq!(b2.broadcast_id, "btest-1");
    assert_eq!(b1.state, threads::ThreadState::Answered);
    assert_eq!(b2.state, threads::ThreadState::Answered);
    let btext = ctl.thread_text(&btid1).unwrap();
    assert!(btext.contains("broadcast: btest-1"), "text is {}", btext);

    // 4) --with-context adds a short handoff block from the sending tab.
    ctl.set_sender_context(
        0,
        "Fix the build",
        "run cargo test",
        "All tests pass",
        "/work/app",
    );
    let ctx_opts = SendOptions {
        with_context: true,
        ..Default::default()
    };
    let rc = ctl.handle_send_ext(
        "a2",
        "check this",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &ctx_opts,
    );
    assert_eq!(rc["ok"], true);
    let batch = drain_injections(&ctl, 1);
    let ic = batch.first().expect("context injection");
    assert!(ic.text.contains("check this"), "text is {}", ic.text);
    assert!(
        ic.text.contains("[BuffDeck context] sender: pc-a/Alpha/a1"),
        "text is {}",
        ic.text
    );
    assert!(ic.text.contains("folder: /work/app"), "text is {}", ic.text);
    assert!(
        ic.text.contains("title: Fix the build"),
        "text is {}",
        ic.text
    );
    assert!(
        ic.text.contains("last prompt: run cargo test"),
        "text is {}",
        ic.text
    );
    assert!(
        ic.text.contains("last reply: All tests pass"),
        "text is {}",
        ic.text
    );
    assert!(ctl.finish_turn(1, "context answer", &ic.text));
    let batch = drain_injections(&ctl, 1);
    assert!(
        batch.first().map(|i| i.text.contains("context answer")) == Some(true),
        "want the reply prompt for the context answer"
    );

    // 5) A cancelled message shows as dropped in its thread; CLEAR OLD
    //    removes resolved rows and keeps pending ones.
    let rp = ctl.handle_send_ext(
        "a2",
        "still waiting",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &SendOptions::default(),
    );
    assert_eq!(rp["ok"], true);
    let _ = drain_injections(&ctl, 1);
    let p_tid = rp["thread_id"].as_str().unwrap_or("").to_string();
    let p_id = rp["id"].as_str().unwrap_or("").to_string();
    assert_eq!(ctl.handle_cancel(&p_id)["ok"], true);
    let p_thread = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == p_tid)
        .expect("cancelled thread");
    assert_eq!(p_thread.state, threads::ThreadState::Dropped);
    assert!(
        p_thread
            .entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Cancelled)
    );
    let rw = ctl.handle_send_ext(
        "a2",
        "keep me pending",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &SendOptions::default(),
    );
    assert_eq!(rw["ok"], true);
    let _ = drain_injections(&ctl, 1);
    let keep_tid = rw["thread_id"].as_str().unwrap_or("").to_string();
    let cleared = ctl.clear_resolved_log();
    assert!(cleared >= 1, "cleared {} rows", cleared);
    let left = ctl.threads();
    assert!(
        left.iter().any(|t| t.id == keep_tid),
        "pending thread was cleared"
    );
    assert!(
        !left.iter().any(|t| t.id == tid),
        "answered thread stayed after CLEAR OLD"
    );
    assert!(
        !left.iter().any(|t| t.id == p_tid),
        "dropped thread stayed after CLEAR OLD"
    );
    let (pending, _) = ctl.message_rows();
    assert!(
        pending
            .iter()
            .any(|row| row.id == rw["id"].as_str().unwrap_or("")),
        "pending row was cleared"
    );

    // 6) A UI-origin send (no waiter, no agent tab) keeps its answer in the
    //    log and thread with no bogus dropped row.
    let ui_opts = SendOptions {
        ui_origin: true,
        ..Default::default()
    };
    let ru = ctl.handle_send_ext(
        "a2",
        "from the messages screen",
        None,
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &ui_opts,
    );
    assert_eq!(ru["ok"], true);
    let ui_tid = ru["thread_id"].as_str().unwrap_or("").to_string();
    let ui_id = ru["id"].as_str().unwrap_or("").to_string();
    let batch = drain_injections(&ctl, 1);
    let iu = batch.first().expect("ui prompt injection");
    assert!(ctl.finish_turn(1, "ui answer", &iu.text));
    assert!(
        ctl.take_injections().is_empty(),
        "a ui reply must not be typed into a tab"
    );
    let (_, dropped_rows) = ctl.message_rows();
    assert!(
        !dropped_rows.iter().any(|d| d.id == ui_id),
        "a ui answer made a dropped row: {:?}",
        dropped_rows
            .iter()
            .map(|d| (d.id.clone(), d.target.clone(), d.note.clone()))
            .collect::<Vec<_>>()
    );
    let ut = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == ui_tid)
        .expect("ui thread");
    assert_eq!(ut.state, threads::ThreadState::Answered);
    assert!(
        ut.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Answer && e.text == "ui answer")
    );

    // 7) Retry keeps the drop reason and stays in the same thread.
    let rr = ctl.handle_send_ext(
        "a2",
        "retry me",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &SendOptions::default(),
    );
    assert_eq!(rr["ok"], true);
    let _ = drain_injections(&ctl, 1);
    let r_tid = rr["thread_id"].as_str().unwrap_or("").to_string();
    let r_id = rr["id"].as_str().unwrap_or("").to_string();
    assert_eq!(ctl.handle_cancel(&r_id)["ok"], true);
    let retried = ctl.handle_retry(&r_id);
    assert_eq!(retried["ok"], true);
    let r_new = retried["id"].as_str().unwrap_or("").to_string();
    assert_ne!(r_new, r_id);
    assert_eq!(retried["thread_id"], r_tid.as_str());
    let batch = drain_injections(&ctl, 1);
    let ir = batch.first().expect("retry injection");
    assert!(ctl.finish_turn(1, "retry answer", &ir.text));
    let _ = drain_injections(&ctl, 1);
    let rt = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == r_tid)
        .expect("retried thread");
    assert_eq!(rt.state, threads::ThreadState::Answered);
    assert!(
        rt.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Dropped && e.text == "cancelled by sender"),
        "drop reason lost: {:?}",
        rt.entries
    );
    assert!(
        rt.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Retried
                && e.text == format!("retried as #{}", r_new)),
        "retry note missing: {:?}",
        rt.entries
    );
    assert!(
        rt.entries
            .iter()
            .any(|e| e.kind == threads::EntryKind::Answer && e.text == "retry answer")
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn attachments_roundtrip_local_and_remote() {
    let _guard = lock_env();
    let home_dir = std::env::temp_dir().join(format!("bd_ctl_files_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home_dir);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home_dir) };
    let _ = fs::create_dir_all(home_dir.join("sub"));
    fs::write(home_dir.join("sub").join("note.txt"), b"hello file").unwrap();
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    // Local send with one file: copied to the inbox, named in the prompt.
    let opts = SendOptions {
        files: vec![home_dir.join("sub").join("note.txt")],
        ..Default::default()
    };
    let r = ctl.handle_send_ext(
        "a2",
        "read this",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &opts,
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let id = r["id"].as_str().unwrap_or("").to_string();
    let tid = r["thread_id"].as_str().unwrap_or("").to_string();
    let (pending, _) = ctl.message_rows();
    let row = pending.iter().find(|x| x.id == id).expect("pending row");
    assert_eq!(row.files, 1);
    let inj = wait_injection(&ctl);
    assert!(inj.text.contains("Attached files:"), "text is {}", inj.text);
    let dest = home_dir.join("inbox").join(&id).join("note.txt");
    assert!(
        inj.text.contains(&dest.display().to_string()),
        "text is {}",
        inj.text
    );
    assert_eq!(fs::read(&dest).unwrap(), b"hello file");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    assert!(ctl.finish_turn(1, "answer with file", &inj.text));
    let _ = ctl.take_injections();
    let t = ctl
        .threads()
        .into_iter()
        .find(|t| t.id == tid)
        .expect("thread");
    assert_eq!(t.files.len(), 1);
    assert_eq!(t.files[0].name, "note.txt");
    assert_eq!(t.files[0].size, 10);
    let text = ctl.thread_text(&tid).unwrap();
    assert!(text.contains("file      note.txt"), "text is {}", text);
    let answered = ctl.log_rows();
    assert_eq!(
        answered.iter().find(|x| x.id == id).map(|x| x.files),
        Some(1)
    );
    // CLEAR OLD removes the inbox files of cleared messages.
    ctl.clear_resolved_log();
    assert!(!dest.exists(), "inbox file stayed after CLEAR OLD");

    // Remote: /msg declares one file, /msg-file stores it here (mode 0600).
    let now = now_ms();
    let msg_body = json!({
        "id": "mfile-1",
        "slot": 0,
        "text": "remote file task",
        "from_label": "Beta/a1",
        "from_pc": "PC-B",
        "reply_url": "http://127.0.0.1:1",
        "thread_id": "tfile-1",
        "files": [{"name": "reported.log", "size": 5}],
    })
    .to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg",
        now,
        "nf-1",
        &msg_body,
    );
    let (st, out) = ctl.handle_fleet_post("/msg", &h, &msg_body);
    assert_eq!(st, 200, "out is {}", out);
    let real = home_dir.join("inbox").join("mfile-1").join("reported.log");
    assert!(!real.exists());
    // Wrong signature: 403 and no file written.
    let mut wrong = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg-file",
        now,
        "nf-2",
        "12345",
    );
    wrong.insert("x-buffdeck-sig".into(), "00".into());
    let (st, _) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &wrong, b"12345");
    assert_eq!(st, 403);
    assert!(!real.exists());
    // Right signature: written with mode 0600.
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg-file",
        now,
        "nf-3",
        "12345",
    );
    let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &h, b"12345");
    assert_eq!(st, 200, "out is {}", out);
    assert_eq!(fs::read(&real).unwrap(), b"12345");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // An undeclared file and a wrong size are refused.
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg-file",
        now,
        "nf-4",
        "12345",
    );
    let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=other.log", &h, b"12345");
    assert_eq!(st, 400, "out is {}", out);
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg-file",
        now,
        "nf-5",
        "123",
    );
    let (st, out) = ctl.handle_fleet_file("message=mfile-1&name=reported.log", &h, b"123");
    assert_eq!(st, 400, "out is {}", out);
    // A 6th declared file is refused before the message is accepted.
    let many: Vec<Value> = (0..6)
        .map(|i| json!({"name": format!("f{}.txt", i), "size": 1}))
        .collect();
    let bad_body = json!({
        "id": "mfile-6", "slot": 0, "text": "too many",
        "from_label": "Beta/a1", "from_pc": "PC-B",
        "reply_url": "http://127.0.0.1:1", "files": many,
    })
    .to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/msg",
        now,
        "nf-6",
        &bad_body,
    );
    let (st, out) = ctl.handle_fleet_post("/msg", &h, &bad_body);
    assert_eq!(st, 400, "out is {}", out);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("at most 5 files")
    );
    // The injected prompt names the inbox copy.
    let inj = drain_injections(&ctl, 1);
    let text = &inj[0].text;
    assert!(text.contains("Attached files:"), "text is {}", text);
    assert!(
        text.contains(&real.display().to_string()),
        "text is {}",
        text
    );
    let _ = fs::remove_dir_all(&home_dir);
}

#[test]
fn remote_actions_need_control_trust_approval_and_rate_limit() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_remote_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let now = now_ms();
    let body = json!({"id": "ra-1", "slot": 0, "action": "start"}).to_string();

    // 1) Trust "messages": 403 and nothing starts.
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-1",
        &body,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body);
    assert_eq!(st, 403, "out is {}", out);
    assert_eq!(out["forbidden"], true);
    assert!(ctl.take_starts().is_empty());

    // 2) Trust "control" + approval on: the action waits for APPROVE.
    peers::set_trust("PC-B", peers::TrustLevel::Control).unwrap();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-2",
        &body,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body);
    assert_eq!(st, 200, "out is {}", out);
    assert_eq!(out["pending"], true, "out is {}", out);
    let reqs = ctl.pending_remote_requests();
    assert_eq!(reqs.len(), 1, "reqs {:?}", reqs);
    assert_eq!(reqs[0].peer, "PC-B");
    assert_eq!(reqs[0].action, "start");
    assert!(ctl.take_starts().is_empty(), "start ran before APPROVE");

    // Rate limit: a second action within 5 s gets 429.
    let body2 = json!({"id": "ra-2", "slot": 1, "action": "stop"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-3",
        &body2,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body2);
    assert_eq!(st, 429, "out is {}", out);
    assert_eq!(out["rate_limited"], true, "out is {}", out);

    // DENY removes the request and logs a denied action entry.
    let r = ctl.resolve_remote_request("ra-1", false);
    assert_eq!(r["ok"], true, "r is {}", r);
    assert!(ctl.pending_remote_requests().is_empty());
    assert!(ctl.take_starts().is_empty(), "denied start ran");
    let saved: Value = serde_json::from_str(&fs::read_to_string(messages_path()).unwrap()).unwrap();
    let entry = saved["log"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["state"] == "action")
        .expect("action log entry");
    assert_eq!(entry["from"], "PC-B");
    assert_eq!(entry["target"], "a1");
    assert_eq!(entry["note"], "denied");
    assert_eq!(entry["text"], "start");
    let list_text = ctl.targets_with_messages();
    assert!(
        list_text.contains("Remote actions ("),
        "text is {}",
        list_text
    );
    assert!(ctl.threads().is_empty(), "actions became threads");

    // 3) Approval on + APPROVE queues the start once.
    {
        ctl.inner.lock().unwrap().remote_rate.clear();
    }
    let body3 = json!({"id": "ra-3", "slot": 0, "action": "start"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-4",
        &body3,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body3);
    assert_eq!(st, 200, "out is {}", out);
    let r = ctl.resolve_remote_request("ra-3", true);
    assert_eq!(r["ok"], true, "r is {}", r);
    assert_eq!(ctl.take_starts(), vec![0]);

    // 3b) Trust dropped while waiting: APPROVE denies the request.
    {
        ctl.inner.lock().unwrap().remote_rate.clear();
    }
    let body_trust = json!({"id": "ra-3b", "slot": 0, "action": "start"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-7",
        &body_trust,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body_trust);
    assert_eq!(st, 200, "out is {}", out);
    assert_eq!(out["pending"], true, "out is {}", out);
    peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
    let r = ctl.resolve_remote_request("ra-3b", true);
    assert_eq!(r["ok"], false, "r is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("no longer has trust control"),
        "r is {}",
        r
    );
    assert!(
        ctl.take_starts().is_empty(),
        "start ran after trust dropped"
    );
    peers::set_trust("PC-B", peers::TrustLevel::Control).unwrap();

    // 3c) Logged out while waiting: APPROVE denies the request.
    {
        ctl.inner.lock().unwrap().remote_rate.clear();
    }
    let body_login = json!({"id": "ra-3c", "slot": 1, "action": "stop"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-8",
        &body_login,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body_login);
    assert_eq!(st, 200, "out is {}", out);
    assert_eq!(out["pending"], true, "out is {}", out);
    let mut routes = test_routes();
    routes.accounts[1].logged_in = false;
    ctl.set_routes(routes);
    let r = ctl.resolve_remote_request("ra-3c", true);
    assert_eq!(r["ok"], false, "r is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("no longer logged in"),
        "r is {}",
        r
    );
    assert!(ctl.take_app_commands().is_empty(), "stop ran after logout");
    ctl.set_routes(test_routes());

    // 4) Not logged in: refused before any approval.
    let mut routes = test_routes();
    routes.accounts[0].logged_in = false;
    ctl.set_routes(routes);
    {
        ctl.inner.lock().unwrap().remote_rate.clear();
    }
    let body4 = json!({"id": "ra-4", "slot": 0, "action": "start"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-5",
        &body4,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body4);
    assert_eq!(st, 400, "out is {}", out);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("not logged in"),
        "out is {}",
        out
    );

    // 5) Approval off: stop runs at once and reaches the app queue.
    ctl.set_remote_approval(false);
    {
        ctl.inner.lock().unwrap().remote_rate.clear();
    }
    let body5 = json!({"id": "ra-5", "slot": 1, "action": "stop"}).to_string();
    let h = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/ctl-action",
        now,
        "na-6",
        &body5,
    );
    let (st, out) = ctl.handle_fleet_post("/ctl-action", &h, &body5);
    assert_eq!(st, 200, "out is {}", out);
    assert_eq!(out["approved"], true, "out is {}", out);
    let cmds = ctl.take_app_commands();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].action, "stop");
    assert_eq!(cmds[0].slot, 1);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn queue_commands_validate_and_normalize() {
    assert!(queue_command_from_json("{bad").is_err());
    assert!(
        queue_command_from_json(r#"{"action":"list"}"#)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        queue_command_from_json(r#"{"action":"status"}"#).unwrap(),
        None
    );
    let on = queue_command_from_json(r#"{"action":"on"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(on, json!({"action": "enable", "on": true}));
    let off = queue_command_from_json(r#"{"action":"off"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(off, json!({"action": "enable", "on": false}));
    let off2 = queue_command_from_json(r#"{"action":"enable","on":false}"#)
        .unwrap()
        .unwrap();
    assert_eq!(off2, json!({"action": "enable", "on": false}));
    let add = queue_command_from_json(r#"{"action":"add","tab":3,"text":"  fix teh queue  "}"#)
        .unwrap()
        .unwrap();
    assert_eq!(add["action"], "add");
    assert_eq!(add["tab"], 3);
    assert_eq!(add["text"], "fix teh queue");
    assert!(queue_command_from_json(r#"{"action":"add","text":"   "}"#).is_err());
    assert!(queue_command_from_json(r#"{"action":"add","tab":12,"text":"x"}"#).is_err());
    assert!(queue_command_from_json(r#"{"action":"add","text":"x","tab":"1"}"#).is_err());
    let assist =
        queue_command_from_json(r#"{"action":"assist","tab":2,"text":"  plan the release  "}"#)
            .unwrap()
            .unwrap();
    assert_eq!(
        assist,
        json!({"action": "assist", "tab": 2, "text": "plan the release"})
    );
    assert!(queue_command_from_json(r#"{"action":"assist","text":"   "}"#).is_err());
    let edit = queue_command_from_json(r#"{"action":"edit","id":2,"text":"new"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(edit, json!({"action": "edit", "id": 2, "text": "new"}));
    assert!(queue_command_from_json(r#"{"action":"edit","id":0,"text":"new"}"#).is_err());
    assert!(queue_command_from_json(r#"{"action":"edit","id":1,"text":" "}"#).is_err());
    let fix = queue_command_from_json(r#"{"action":"fix","tab":1,"id":4}"#)
        .unwrap()
        .unwrap();
    assert_eq!(fix, json!({"action": "fix", "id": 4, "tab": 1}));
    let undo = queue_command_from_json(r#"{"action":"undo"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(undo, json!({"action": "undo", "id": null}));
    let up = queue_command_from_json(r#"{"action":"move","id":1,"by":-1}"#)
        .unwrap()
        .unwrap();
    assert_eq!(up, json!({"action": "move", "id": 1, "by": -1}));
    let to = queue_command_from_json(r#"{"action":"move","id":1,"to":2}"#)
        .unwrap()
        .unwrap();
    assert_eq!(to, json!({"action": "move", "id": 1, "to": 2}));
    assert!(queue_command_from_json(r#"{"action":"move","id":1}"#).is_err());
    assert!(queue_command_from_json(r#"{"action":"move","id":1,"to":99}"#).is_err());
    assert!(queue_command_from_json(r#"{"action":"delete","id":5}"#).is_ok());
    assert!(queue_command_from_json(r#"{"action":"delete"}"#).is_err());
    let pause = queue_command_from_json(r#"{"action":"pause"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(pause, json!({"action": "pause", "on": true}));
    let resume = queue_command_from_json(r#"{"action":"resume","tab":2}"#)
        .unwrap()
        .unwrap();
    assert_eq!(resume, json!({"action": "pause", "on": false, "tab": 2}));
    let clear = queue_command_from_json(r#"{"action":"clear","tab":0}"#)
        .unwrap()
        .unwrap();
    assert_eq!(clear, json!({"action": "clear", "tab": 0}));
    let err = queue_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
    assert!(err.contains("unknown queue action"));
    let long = format!(
        r#"{{"action":"add","text":"{}"}}"#,
        "x".repeat(crate::queue::MAX_PROMPT_CHARS + 1)
    );
    assert!(queue_command_from_json(&long).is_err());
}

#[test]
fn autonomy_commands_validate_and_normalize() {
    assert!(autonomy_command_from_json("{bad").is_err());
    for body in [
        r#"{}"#,
        r#"{"action":"status"}"#,
        r#"{"action":"show"}"#,
        r#"{"action":"STATUS"}"#,
    ] {
        assert_eq!(autonomy_command_from_json(body).unwrap(), None);
    }
    for action in ["on", "start", "enable", "ON"] {
        let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
            .unwrap()
            .unwrap();
        assert_eq!(c["action"], "on", "{action}");
    }
    for action in ["off", "stop", "disable", "STOP"] {
        let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
            .unwrap()
            .unwrap();
        assert_eq!(c["action"], "off", "{action}");
    }
    for action in ["run", "now", "RUN"] {
        let c = autonomy_command_from_json(&format!(r#"{{"action":"{action}"}}"#))
            .unwrap()
            .unwrap();
        assert_eq!(c["action"], "run", "{action}");
    }
    let sched = autonomy_command_from_json(r#"{"action":"schedule","start":"7:05","end":"22:00"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(
        sched,
        json!({"action": "schedule", "start": "07:05", "end": "22:00"})
    );
    for body in [
        r#"{"action":"schedule","start":"off","end":"off"}"#,
        r#"{"action":"schedule","start":"","end":""}"#,
    ] {
        let c = autonomy_command_from_json(body).unwrap().unwrap();
        assert_eq!(c, json!({"action": "schedule", "start": "", "end": ""}));
    }
    // A bare schedule action must not clear the window by accident.
    let err = autonomy_command_from_json(r#"{"action":"schedule"}"#).unwrap_err();
    assert!(err.contains("needs two HH:MM times"), "{}", err);
    assert!(autonomy_command_from_json(r#"{"action":"schedule","start":"off"}"#).is_err());
    assert!(autonomy_command_from_json(r#"{"action":"schedule","start":"22:00"}"#).is_err());
    assert!(
        autonomy_command_from_json(r#"{"action":"schedule","start":"25:00","end":"07:00"}"#)
            .is_err()
    );
    assert!(
        autonomy_command_from_json(r#"{"action":"schedule","start":"07:00","end":"07:00"}"#)
            .is_err()
    );
    let err = autonomy_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
    assert!(err.contains("unknown autonomy action"), "{}", err);
    assert!(err.contains("status|on|off|run"), "{}", err);
    // AM6 limits: validate both ranges and accept the aliases.
    let lim = autonomy_command_from_json(r#"{"action":"limits","max_parallel":2,"daily_cap":25}"#)
        .unwrap()
        .unwrap();
    assert_eq!(
        lim,
        json!({"action": "limits", "max_parallel": 2, "daily_cap": 25})
    );
    let lim = autonomy_command_from_json(r#"{"action":"limits","parallel":1}"#)
        .unwrap()
        .unwrap();
    assert_eq!(lim, json!({"action": "limits", "max_parallel": 1}));
    let lim = autonomy_command_from_json(r#"{"action":"limits","daily":999}"#)
        .unwrap()
        .unwrap();
    assert_eq!(lim, json!({"action": "limits", "daily_cap": 999}));
    assert!(autonomy_command_from_json(r#"{"action":"limits"}"#).is_err());
    for body in [
        r#"{"action":"limits","parallel":0}"#,
        r#"{"action":"limits","parallel":5}"#,
        r#"{"action":"limits","max_parallel":"2"}"#,
        r#"{"action":"limits","daily":0}"#,
        r#"{"action":"limits","daily":1000}"#,
        r#"{"action":"limits","daily_cap":true}"#,
    ] {
        assert!(autonomy_command_from_json(body).is_err(), "{body}");
    }
    // AM10 goal-to-project: validates name and short goal, accepts goal/idea.
    let goal = autonomy_command_from_json(
        r#"{"action":"goal","name":" goal-demo ","idea":"  build   a notes app "}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        goal,
        json!({"action": "goal", "name": "goal-demo", "goal": "build a notes app"})
    );
    let goal_alias =
        autonomy_command_from_json(r#"{"action":"project","name":"demo","goal":"make a page"}"#)
            .unwrap()
            .unwrap();
    assert_eq!(goal_alias["action"], "goal");
    assert_eq!(goal_alias["goal"], "make a page");
    // AM-B1 goal templates: template alone is enough, an idea overrides the
    // template goal, and the template id is normalized and validated.
    let goal_tpl = autonomy_command_from_json(
        r#"{"action":"goal","name":"tpl-demo","template":" Notes-App "}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        goal_tpl,
        json!({"action": "goal", "name": "tpl-demo", "goal": "", "template": "notes-app"})
    );
    let goal_both = autonomy_command_from_json(
        r#"{"action":"goal","name":"tpl-demo","idea":"  custom goal ","template":"notes-app"}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(goal_both["goal"], "custom goal");
    assert_eq!(goal_both["template"], "notes-app");
    for body in [
        r#"{"action":"goal","name":"demo"}"#,
        r#"{"action":"goal","name":"demo","idea":"   "}"#,
        r#"{"action":"goal","name":".hidden","idea":"x"}"#,
        r#"{"action":"goal","name":"../escape","idea":"x"}"#,
        r#"{"action":"goal","name":"demo","idea":true}"#,
        r#"{"action":"goal","name":"demo","template":"../bad"}"#,
        r#"{"action":"goal","name":"demo","template":"   "}"#,
        r#"{"action":"goal","name":"demo","template":true}"#,
        r#"{"action":"goal","name":"demo","idea":"   ","template":"../bad"}"#,
    ] {
        assert!(autonomy_command_from_json(body).is_err(), "{body}");
    }
    let long_goal = "x".repeat(crate::project::GOAL_MAX_CHARS + 1);
    let body = json!({"action": "goal", "name": "demo", "idea": long_goal}).to_string();
    assert!(autonomy_command_from_json(&body).is_err());
}

fn same_path(a: &str, b: &str) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[test]
fn goal_project_creates_folder_map_build_and_plan_task() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_goal_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let root = home.join("projects");
    fs::create_dir_all(&root).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
    let ctl = Control::start();

    let out = ctl.handle_goal_project_in(&root, " goal-demo ", "  make a small notes app  ");
    assert_eq!(out["ok"], true, "{out}");
    let path = root.join("goal-demo");
    let folder = path.to_string_lossy().to_string();
    assert_eq!(out["name"], "goal-demo");
    assert_eq!(out["path"], folder.as_str());
    assert!(path.is_dir());
    assert!(fs::read_dir(&path).unwrap().next().is_none());
    let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
    // Parse the JSON so Windows backslashes in the path are compared as
    // decoded strings (the raw file escapes them as `\\`).
    let map_json: serde_json::Value = serde_json::from_str(&map).unwrap();
    assert_eq!(map_json["projects"][0]["name"], "goal-demo", "{map}");
    assert_eq!(map_json["projects"][0]["path"], folder.as_str(), "{map}");
    let bid = out["build"]["id"].as_str().unwrap().to_string();
    let tid = out["task"]["id"].as_str().unwrap().to_string();
    assert_eq!(out["build"]["phase"], "plan");
    assert!(same_path(
        out["build"]["folder"].as_str().unwrap(),
        folder.as_str()
    ));
    assert_eq!(out["build"]["project"], "goal-demo");
    assert_eq!(out["task"]["stage"], "plan");
    assert_eq!(out["task"]["status"], "pending");
    assert_eq!(out["task"]["build_id"], bid.as_str());
    assert!(same_path(
        out["task"]["folder"].as_str().unwrap(),
        folder.as_str()
    ));
    let builds = crate::build::list(None);
    assert!(
        builds
            .iter()
            .any(|b| b.id == bid && same_path(&b.folder, &folder) && b.phase == "plan"),
        "{builds:?}"
    );
    let tasks = crate::autopilot::list(None, None);
    assert!(
        tasks.iter().any(|t| t.id == tid
            && t.stage == "plan"
            && t.status == "pending"
            && t.build_id == bid
            && same_path(&t.folder, &folder)),
        "{tasks:?}"
    );

    // Bad name refused, nothing created; existing folder refused with no
    // duplicate build; PLAN gate refuses before creating any folder.
    let bad = ctl.handle_goal_project_in(&root, ".hidden", "build x");
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(!root.join(".hidden").exists());
    let dup = ctl.handle_goal_project_in(&root, "goal-demo", "another goal");
    assert_eq!(dup["ok"], false, "{dup}");
    assert_eq!(
        crate::build::list(None)
            .iter()
            .filter(|b| b.project == "goal-demo")
            .count(),
        1
    );
    ctl.set_plan_block(true);
    let blocked = ctl.handle_goal_project_in(&root, "blocked-goal", "another goal");
    assert_eq!(blocked["ok"], false, "{blocked}");
    assert!(
        blocked["error"]
            .as_str()
            .unwrap_or("")
            .contains("PLAN mode"),
        "{blocked}"
    );
    assert!(!root.join("blocked-goal").exists());
    ctl.set_plan_block(false);

    // Two simultaneous requests for the same name: exactly one succeeds
    // and only one build is created for it.
    let race = std::thread::scope(|s| {
        let a = s.spawn(|| ctl.handle_goal_project_in(&root, "race-goal", "first goal"));
        let b = s.spawn(|| ctl.handle_goal_project_in(&root, "race-goal", "second goal"));
        (a.join().unwrap(), b.join().unwrap())
    });
    let oks = [race.0["ok"].as_bool(), race.1["ok"].as_bool()]
        .iter()
        .filter(|x| **x == Some(true))
        .count();
    assert_eq!(oks, 1, "race results: {race:?}");
    assert_eq!(
        crate::build::list(None)
            .iter()
            .filter(|b| b.project == "race-goal")
            .count(),
        1
    );
    assert!(root.join("race-goal").is_dir());
    assert!(root.join("race-goal").read_dir().unwrap().next().is_none());

    // Build-failure rollback: make builds.json a directory so the build
    // save fails after the folder exists; the folder and map entry are
    // removed and no build is left behind.
    let builds_file = home.join("cfg").join("builds.json");
    let _ = fs::remove_file(&builds_file);
    fs::create_dir_all(&builds_file).unwrap();
    let failed = ctl.handle_goal_project_in(&root, "rollback-goal", "a goal that fails");
    assert_eq!(failed["ok"], false, "{failed}");
    assert!(
        failed["error"].as_str().unwrap_or("").contains("removed"),
        "{failed}"
    );
    assert!(!root.join("rollback-goal").exists(), "{failed}");
    let map = fs::read_to_string(root.join(".projmap.json")).unwrap();
    assert!(!map.contains("rollback-goal"), "{map}");
    assert_eq!(
        crate::build::list(None)
            .iter()
            .filter(|b| b.project == "rollback-goal")
            .count(),
        0
    );
    let _ = fs::remove_dir_all(&builds_file);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn goal_templates_save_list_build_and_apply() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_goal_tpl_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let root = home.join("projects");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(home.join("cfg")).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
    let ctl = Control::start();

    // Save and list through the control handlers; duplicates collapse.
    let saved = ctl.handle_goal_template_save(
        "Notes-App",
        "Notes App",
        "  Make   a notes app  ",
        &["Add list".into(), "Add save".into(), "add list".into()],
    );
    assert_eq!(saved["ok"], true, "{saved}");
    assert_eq!(saved["created"], true, "{saved}");
    assert_eq!(saved["template"]["id"], "notes-app");
    assert_eq!(saved["template"]["name"], "Notes App");
    assert_eq!(saved["template"]["goal"], "Make a notes app");
    assert_eq!(saved["template"]["tasks"].as_array().unwrap().len(), 2);
    let listed = ctl.handle_goal_template_list();
    assert_eq!(listed["ok"], true, "{listed}");
    assert_eq!(listed["templates"].as_array().unwrap().len(), 1);
    assert_eq!(listed["templates"][0]["id"], "notes-app");

    // Update keeps one entry; bad saves are refused and change nothing.
    let updated = ctl.handle_goal_template_save("notes-app", "", "Better notes", &[]);
    assert_eq!(updated["ok"], true, "{updated}");
    assert_eq!(updated["created"], false, "{updated}");
    assert_eq!(updated["template"]["name"], "notes-app");
    assert_eq!(
        ctl.handle_goal_template_list()["templates"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    for bad in [
        ctl.handle_goal_template_save("../bad", "x", "goal", &[]),
        ctl.handle_goal_template_save("empty-goal", "x", "   ", &[]),
        ctl.handle_goal_template_save("notes-app", "x", "goal", &["".into()]),
    ] {
        assert_eq!(bad["ok"], false, "{bad}");
    }

    // Re-save with tasks for applying.
    let saved = ctl.handle_goal_template_save(
        "notes-app",
        "Notes App",
        "Make a notes app",
        &["Add list".into(), "Add save".into()],
    );
    assert_eq!(saved["ok"], true, "{saved}");

    // A missing template is refused before any project folder is made.
    let missing = ctl.handle_goal_project_with_template_in(&root, "missing-tpl", "", Some("nope"));
    assert_eq!(missing["ok"], false, "{missing}");
    assert!(
        missing["error"]
            .as_str()
            .unwrap_or("")
            .contains("not found"),
        "{missing}"
    );
    assert!(!root.join("missing-tpl").exists());
    assert!(fs::read_dir(&root).unwrap().next().is_none());

    // Goal project with a template uses the template goal and adds the
    // template tasks as pending work on the new build.
    let out = ctl.handle_goal_project_with_template_in(&root, "tpl-demo", "", Some("notes-app"));
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["name"], "tpl-demo");
    assert_eq!(out["project"], "tpl-demo");
    assert_eq!(out["template"]["id"], "notes-app");
    assert_eq!(out["template"]["name"], "Notes App");
    let bid = out["build"]["id"].as_str().unwrap().to_string();
    let plan_id = out["task"]["id"].as_str().unwrap().to_string();
    let folder = root.join("tpl-demo").to_string_lossy().to_string();
    assert_eq!(out["path"], folder.as_str());
    assert_eq!(out["build"]["phase"], "plan");
    assert_eq!(out["build"]["project"], "tpl-demo");
    assert!(same_path(
        out["build"]["folder"].as_str().unwrap(),
        folder.as_str()
    ));
    assert!(
        out["build"]["goal"]
            .as_str()
            .unwrap_or("")
            .contains("Make a notes app"),
        "{out}"
    );
    let tpl_tasks = out["template_tasks"].as_array().unwrap();
    assert_eq!(tpl_tasks.len(), 2, "{out}");
    let tasks = crate::autopilot::list(None, None);
    let built: Vec<_> = tasks
        .iter()
        .filter(|t| t.build_id == bid && t.stage == "build")
        .collect();
    assert_eq!(built.len(), 2, "{tasks:?}");
    for (task, want) in built.iter().zip(["Add list", "Add save"]) {
        assert_eq!(task.title.as_str(), want);
        assert_eq!(task.status, "pending");
        assert_eq!(task.project, "tpl-demo");
        assert!(same_path(&task.folder, &folder));
        assert!(
            task.source.starts_with("goal-template:notes-app:"),
            "{task:?}"
        );
        assert!(task.detail.contains("Notes App"), "{task:?}");
        assert_eq!(
            task.id,
            tpl_tasks[if want == "Add list" { 0 } else { 1 }]["id"]
        );
        assert_ne!(task.id, plan_id);
        // Template work waits on the plan task: it is not ready and cannot
        // be claimed while the plan is still pending.
        assert_eq!(task.depends_on, vec![plan_id.clone()], "{task:?}");
        assert!(
            !crate::autopilot::is_ready(task, &tasks),
            "template task ready before the plan is done: {task:?}"
        );
    }
    assert_eq!(crate::build::get(&bid).unwrap().plan_task_id, plan_id);
    let blocked_claim = crate::autopilot::claim(&built[0].id, "a1", 12400).unwrap_err();
    assert!(blocked_claim.contains("dependencies"), "{blocked_claim}");
    let done_plan = crate::autopilot::finish(&plan_id, "plan done", true, 12500).unwrap();
    assert_eq!(done_plan.status, "done");
    let after_plan = crate::autopilot::list(None, None);
    let first_work = after_plan
        .iter()
        .find(|t| t.id == built[0].id)
        .expect("template task");
    assert!(
        crate::autopilot::is_ready(first_work, &after_plan),
        "template task still blocked after the plan is done: {first_work:?}"
    );

    // An explicit goal overrides the template goal; the template tasks
    // still attach to the build.
    let out2 = ctl.handle_goal_project_with_template_in(
        &root,
        "tpl-override",
        "custom goal",
        Some("notes-app"),
    );
    assert_eq!(out2["ok"], true, "{out2}");
    assert_eq!(out2["build"]["goal"], "custom goal");
    assert_eq!(out2["template_tasks"].as_array().unwrap().len(), 2);

    // Build-from-template in an existing folder (the CODE path): one plan
    // task plus the template tasks, with the folder name as the project.
    let folder_s = root.join("tpl-demo").to_string_lossy().to_string();
    let bo = ctl.handle_build_from_template(
        "notes-app",
        &folder_s,
        "",
        "",
        "code goal",
        "",
        0,
        true,
        None,
    );
    assert_eq!(bo["ok"], true, "{bo}");
    let bbid = bo["build"]["id"].as_str().unwrap().to_string();
    assert_eq!(bo["build"]["title"], "Notes App");
    assert_eq!(bo["build"]["goal"], "code goal");
    assert_eq!(bo["build"]["project"], "tpl-demo");
    assert_eq!(bo["template"]["id"], "notes-app");
    assert_eq!(bo["template_tasks"].as_array().unwrap().len(), 2);
    let bt = crate::autopilot::list(None, None);
    assert_eq!(
        bt.iter()
            .filter(|t| t.build_id == bbid && t.stage == "build")
            .count(),
        2
    );
    assert_eq!(
        bt.iter()
            .filter(|t| t.build_id == bbid && t.stage == "plan")
            .count(),
        1
    );
    // Without a goal override the template goal is used.
    let bo2 = ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
    assert_eq!(bo2["ok"], true, "{bo2}");
    assert_eq!(bo2["build"]["goal"], "Make a notes app");

    // PLAN mode blocks template builds; remove reports a missing id.
    ctl.set_plan_block(true);
    let blocked =
        ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
    assert_eq!(blocked["ok"], false, "{blocked}");
    assert!(
        blocked["error"]
            .as_str()
            .unwrap_or("")
            .contains("PLAN mode"),
        "{blocked}"
    );
    ctl.set_plan_block(false);

    let rm = ctl.handle_goal_template_remove("notes-app");
    assert_eq!(rm["ok"], true, "{rm}");
    assert_eq!(rm["removed"], true, "{rm}");
    let rm2 = ctl.handle_goal_template_remove("notes-app");
    assert_eq!(rm2["ok"], false, "{rm2}");
    assert!(
        rm2["error"].as_str().unwrap_or("").contains("not found"),
        "{rm2}"
    );
    let gone =
        ctl.handle_build_from_template("notes-app", &folder_s, "", "", "", "", 0, true, None);
    assert_eq!(gone["ok"], false, "{gone}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn goal_template_http_route_validates_and_round_trips() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_goal_tpl_http_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("cfg")).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
    let ctl = Control::start();

    let bad_json = handle_goal_template_http(&ctl, "{bad");
    assert_eq!(bad_json["ok"], false, "{bad_json}");
    assert!(
        bad_json["error"]
            .as_str()
            .unwrap_or("")
            .contains("bad JSON")
    );

    let empty = handle_goal_template_http(&ctl, "{}");
    assert_eq!(empty["ok"], true, "{empty}");
    assert_eq!(empty["templates"].as_array().unwrap().len(), 0);

    let bad_task =
        handle_goal_template_http(&ctl, r#"{"action":"save","id":"x","goal":"g","tasks":[1]}"#);
    assert_eq!(bad_task["ok"], false, "{bad_task}");
    assert!(
        bad_task["error"]
            .as_str()
            .unwrap_or("")
            .contains("only strings"),
        "{bad_task}"
    );
    let bad_tasks = handle_goal_template_http(
        &ctl,
        r#"{"action":"save","id":"x","goal":"g","tasks":"nope"}"#,
    );
    assert_eq!(bad_tasks["ok"], false, "{bad_tasks}");
    assert!(
        bad_tasks["error"]
            .as_str()
            .unwrap_or("")
            .contains("list of strings"),
        "{bad_tasks}"
    );

    let saved = handle_goal_template_http(
        &ctl,
        r#"{"action":"save","id":"Route-Tpl","name":"Route Temp","goal":"  route   goal  ","tasks":["One","Two"]}"#,
    );
    assert_eq!(saved["ok"], true, "{saved}");
    assert_eq!(saved["created"], true, "{saved}");
    assert_eq!(saved["template"]["id"], "route-tpl");
    assert_eq!(saved["template"]["goal"], "route goal");
    assert_eq!(saved["template"]["tasks"].as_array().unwrap().len(), 2);

    let updated = handle_goal_template_http(
        &ctl,
        r#"{"action":"upsert","id":"route-tpl","goal":"new goal","tasks":[]}"#,
    );
    assert_eq!(updated["ok"], true, "{updated}");
    assert_eq!(updated["created"], false, "{updated}");
    let listed = handle_goal_template_http(&ctl, r#"{"action":"list"}"#);
    assert_eq!(listed["templates"].as_array().unwrap().len(), 1);
    assert_eq!(listed["templates"][0]["goal"], "new goal");
    // An omitted name falls back to the id on update, like the CLI.
    assert_eq!(listed["templates"][0]["name"], "route-tpl");

    let removed = handle_goal_template_http(&ctl, r#"{"action":"delete","id":"route-tpl"}"#);
    assert_eq!(removed["ok"], true, "{removed}");
    assert_eq!(removed["removed"], true, "{removed}");
    let removed_again = handle_goal_template_http(&ctl, r#"{"action":"rm","id":"route-tpl"}"#);
    assert_eq!(removed_again["ok"], false, "{removed_again}");
    assert!(
        removed_again["error"]
            .as_str()
            .unwrap_or("")
            .contains("not found"),
        "{removed_again}"
    );
    let unknown = handle_goal_template_http(&ctl, r#"{"action":"dance"}"#);
    assert_eq!(unknown["ok"], false, "{unknown}");
    assert!(
        unknown["error"]
            .as_str()
            .unwrap_or("")
            .contains("unknown goal template action"),
        "{unknown}"
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn autonomy_commands_queue_and_status_round_trip() {
    // Control::start() writes ctl.env and the helper under buffdeck_home(),
    // so bind a temp home under lock_env() like the sibling tests.
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_autonomy_cmd_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("cfg")).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", home.join("cfg")) };
    let ctl = Control::start();
    assert_eq!(ctl.autonomy_status(), Value::Null);
    let out = ctl.request_autonomy_command(json!({"action": "on"}));
    assert_eq!(out["ok"], true, "resp is {}", out);
    assert_eq!(out["queued"], true, "resp is {}", out);
    let queued = ctl.take_autonomy_commands();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0]["action"], "on");
    assert!(ctl.take_autonomy_commands().is_empty());
    ctl.set_autonomy_status(json!({"on": true, "waiting": 2}));
    assert_eq!(ctl.autonomy_status()["on"], true);
    assert_eq!(ctl.autonomy_status()["waiting"], 2);
    // The queue holds at most 32 commands, then refuses with a clear error.
    for _ in 0..32 {
        let out = ctl.request_autonomy_command(json!({"action": "run"}));
        assert_eq!(out["ok"], true, "resp is {}", out);
    }
    let over = ctl.request_autonomy_command(json!({"action": "run"}));
    assert_eq!(over["ok"], false, "resp is {}", over);
    assert!(
        over["error"]
            .as_str()
            .is_some_and(|e| e.contains("too many autonomy commands")),
        "resp is {}",
        over
    );
    assert_eq!(ctl.take_autonomy_commands().len(), 32);
    drop(ctl);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn brain_commands_validate_and_normalize() {
    assert!(brain_command_from_json("{bad").is_err());
    assert_eq!(
        brain_command_from_json(r#"{"action":"status"}"#).unwrap(),
        None
    );
    let on = brain_command_from_json(r#"{"action":"on","account":2}"#)
        .unwrap()
        .unwrap();
    assert_eq!(on["action"], "on");
    assert_eq!(on["account"], 2);
    assert!(brain_command_from_json(r#"{"action":"on","account":9}"#).is_err());
    let on_auto = brain_command_from_json(r#"{"action":"on","account":"auto"}"#)
        .unwrap()
        .unwrap();
    assert_eq!(on_auto["action"], "on");
    assert_eq!(on_auto["account"], "auto");
    let away = brain_command_from_json(r#"{"action":"away","on":true}"#)
        .unwrap()
        .unwrap();
    assert_eq!(away["action"], "away");
    assert_eq!(away["on"], true);
    assert!(brain_command_from_json(r#"{"action":"away"}"#).is_err());
    let ask = brain_command_from_json(r#"{"action":"ask","text":"  plan   next  "}"#)
        .unwrap()
        .unwrap();
    assert_eq!(ask["action"], "ask");
    assert_eq!(ask["text"], "plan next");
    assert!(brain_command_from_json(r#"{"action":"ask","text":"   "}"#).is_err());
    let long = format!(r#"{{"action":"ask","text":"{}"}}"#, "word ".repeat(1200));
    let long = brain_command_from_json(&long).unwrap().unwrap();
    assert!(long["text"].as_str().unwrap().chars().count() <= crate::brain::MAX_BRAIN_TEXT_CHARS);
    for a in ["off", "start", "idle", "wake"] {
        let c = brain_command_from_json(&format!(r#"{{"action":"{a}"}}"#))
            .unwrap()
            .unwrap();
        assert_eq!(c["action"], a);
    }
    let err = brain_command_from_json(r#"{"action":"dance"}"#).unwrap_err();
    assert!(err.contains("unknown brain action"));
}

#[test]
fn brain_night_action_validates_on_flag() {
    let on = brain_command_from_json(r#"{"action":"night","on":true}"#)
        .unwrap()
        .unwrap();
    assert_eq!(on["action"], "night");
    assert_eq!(on["on"], true);
    let off = brain_command_from_json(r#"{"action":"night","on":false}"#)
        .unwrap()
        .unwrap();
    assert_eq!(off["action"], "night");
    assert_eq!(off["on"], false);
    // Case-insensitive action name works the same way.
    let upper = brain_command_from_json(r#"{"action":"NIGHT","on":true}"#)
        .unwrap()
        .unwrap();
    assert_eq!(upper["on"], true);
    // Missing or non-bool `on` is refused with a clear error.
    for body in [
        r#"{"action":"night"}"#,
        r#"{"action":"night","on":"true"}"#,
        r#"{"action":"night","on":1}"#,
        r#"{"action":"night","on":null}"#,
    ] {
        let err = brain_command_from_json(body).unwrap_err();
        assert!(err.contains("night needs on: true or on: false"), "{}", err);
    }
}

#[test]
fn brain_tab_sender_gets_reply_in_brain_tab() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_brain_tab_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let opts = SendOptions {
        from_tab: Some(4),
        ..Default::default()
    };
    let r = ctl.handle_send_ext(
        "a2",
        "brain task",
        Some(0),
        false,
        0,
        mailbox::DEFAULT_HOLD_MS,
        &opts,
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let batch = drain_injections(&ctl, 1);
    let task = batch.first().expect("task injection");
    assert_eq!(task.slot, 1);
    assert_eq!(task.tab, None);
    assert!(ctl.finish_turn(1, "brain answer", &task.text));
    let batch = drain_injections(&ctl, 1);
    let reply = batch.first().expect("reply injection");
    assert_eq!(reply.slot, 0, "brain tab belongs to a1");
    assert_eq!(reply.tab, Some(4), "reply goes to the brain chat tab");
    assert!(
        reply.text.contains("brain answer"),
        "text is {}",
        reply.text
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn auto_pair_initiate_offers_key_and_stores_peer() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_autopair_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(
            &mut s,
            200,
            "application/json",
            r#"{"ok":true,"name":"FAKE-PC"}"#,
        );
        req
    });
    let addr = format!("127.0.0.1:{}", port);
    let r = auto_pair_initiate(
        &addr,
        "FAKE-PC",
        "bd-ffffffffffffffff",
        "pc-a",
        "bd-0000000000000001",
        "127.0.0.1:8791",
    );
    assert_eq!(r, Ok(true));
    let req = peer.join().unwrap();
    assert_eq!(req.path, "/pair/auto");
    let body: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(body["beacon_id"], "bd-0000000000000001");
    assert_eq!(body["addr"], "127.0.0.1:8791");
    let key_hex = body["key_hex"].as_str().unwrap();
    assert_eq!(key_hex.len(), 64);
    let list = peers::load_peers();
    let p = peers::find_peer(&list, "FAKE-PC").expect("peer saved");
    assert!(p.auto);
    assert_eq!(p.key_hex, key_hex);
    assert_eq!(p.beacon_id, "bd-ffffffffffffffff");
    // Higher beacon id only asks the other PC to start: no key, no peer saved.
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let req = read_http_request(&mut s, 64 * 1024).unwrap();
        write_http(
            &mut s,
            200,
            "application/json",
            r#"{"ok":true,"ignored":true}"#,
        );
        req
    });
    let addr = format!("127.0.0.1:{}", port);
    let r = auto_pair_initiate(
        &addr,
        "FAKE-PC2",
        "bd-0000000000000001",
        "pc-a",
        "bd-ffffffffffffffff",
        "127.0.0.1:8791",
    );
    assert_eq!(r, Ok(false));
    let req = peer.join().unwrap();
    let body: Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(body["key_hex"], "");
    assert!(peers::find_peer(&peers::load_peers(), "FAKE-PC2").is_none());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn pair_auto_rejects_bad_input() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_autopair_bad_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    let (st, _) = ctl.handle_pair_auto("not json", "127.0.0.1");
    assert_eq!(st, 400);
    let (st, _) = ctl.handle_pair_auto(r#"{"beacon_id":"bd-1","addr":"127.0.0.1:1"}"#, "10.0.0.9");
    assert_eq!(st, 403);
    let (st, _) = ctl.handle_pair_auto(r#"{"beacon_id":"","addr":"127.0.0.1:1"}"#, "127.0.0.1");
    assert_eq!(st, 400);
    let (st, _) = ctl.handle_pair_auto(r#"{"beacon_id":"bd-1","addr":"nope"}"#, "127.0.0.1");
    assert_eq!(st, 400);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn mail_send_and_read_through_control() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_mail_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    let mut routes = test_routes();
    routes.accounts[2].logged_in = false;
    ctl.set_routes(routes);
    // Logged-in accounts accept mail; a held/logged-out account is refused.
    let r = ctl.handle_mail_send("a1", "note for alpha", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_mail_send("a3", "not logged in", Some(0));
    assert_eq!(r["ok"], false, "logged-out account must be refused: {}", r);
    // A logged-in account that is off (opt-in) is refused too.
    let mut routes = test_routes();
    routes.accounts[2].logged_in = true;
    ctl.set_routes(routes);
    let r = ctl.handle_mail_send("a3", "off account", Some(0));
    assert_eq!(r["ok"], false, "off account must be refused: {}", r);
    let r = ctl.handle_mail_status();
    assert_eq!(r["total"], 1);
    let r = ctl.handle_mail_read(Some(0), true);
    assert_eq!(r["count"], 1);
    assert_eq!(r["messages"][0]["text"], "note for alpha");
    assert_eq!(r["messages"][0]["from"], "pc-a/a1");
    // peek did not mark it read
    assert_eq!(ctl.handle_mail_status()["total"], 1);
    let r = ctl.handle_mail_read(Some(0), false);
    assert_eq!(r["count"], 1);
    assert_eq!(ctl.handle_mail_status()["total"], 0);
    // Signed remote mail from a paired peer lands in the local mailbox.
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let body = json!({"from": "a2", "slot": 0, "text": "from linux"}).to_string();
    let ts = now_ms();
    let headers = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/mail",
        ts,
        "n-mail-1",
        &body,
    );
    let (st, out) = ctl.handle_fleet_post("/mail", &headers, &body);
    assert_eq!(st, 200, "resp is {}", out);
    let r = ctl.handle_mail_read(Some(0), false);
    assert_eq!(r["count"], 1);
    assert_eq!(r["messages"][0]["from"], "PC-B/a2");
    assert_eq!(r["messages"][0]["text"], "from linux");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn bus_post_read_wait_and_remote() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_bus_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let r = ctl.handle_bus_post("build", "windows build green", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["event"]["seq"], 1);
    assert_eq!(r["event"]["from"], "pc-a/a1");
    let r = ctl.handle_bus_read(Some("build"), 0, 0);
    assert_eq!(r["events"].as_array().unwrap().len(), 1);
    assert_eq!(r["head"], 1);
    // wait with since=1 times out quickly when nothing new arrives.
    let r = ctl.handle_bus_wait(Some("build"), 1, 150);
    assert_eq!(r["timed_out"], true);
    // Signed remote bus event from a paired peer lands in the local bus.
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let body = json!({
        "id": "ev-remote-1",
        "topic": "build",
        "from": "a2",
        "text": "linux build green",
        "at": now_ms()
    })
    .to_string();
    let ts = now_ms();
    let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/bus", ts, "n-bus-1", &body);
    let (st, out) = ctl.handle_fleet_post("/bus", &headers, &body);
    assert_eq!(st, 200, "resp is {}", out);
    let r = ctl.handle_bus_read(Some("build"), 1, 0);
    assert_eq!(r["events"].as_array().unwrap().len(), 1);
    assert_eq!(r["events"][0]["from"], "PC-B/a2");
    assert_eq!(r["events"][0]["text"], "linux build green");
    // Duplicate remote event is accepted but not stored twice.
    let ts2 = now_ms();
    let headers2 = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/bus",
        ts2,
        "n-bus-2",
        &body,
    );
    let (st, out) = ctl.handle_fleet_post("/bus", &headers2, &body);
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["duplicate"], true);
    let r = ctl.handle_bus_status();
    assert_eq!(r["total"], 2);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn remote_bus_clamps_sender_timestamp() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_bus_ts_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let far_future = now_ms() + 10 * 365 * 24 * 60 * 60 * 1000;
    let send = |i: usize| -> (u16, Value) {
        let body = json!({
            "id": format!("ev-future-{}", i),
            "topic": "build",
            "from": "a2",
            "text": format!("future {}", i),
            "at": far_future
        })
        .to_string();
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/bus",
            ts,
            &format!("n-future-{}", i),
            &body,
        );
        ctl.handle_fleet_post("/bus", &headers, &body)
    };
    let before = now_ms();
    let (st, out) = send(0);
    assert_eq!(st, 200, "resp is {}", out);
    let r = ctl.handle_bus_read(Some("build"), 0, 0);
    let stored_at = r["events"][0]["at"].as_i64().unwrap();
    assert!(
        stored_at >= before && stored_at <= now_ms() + 60_000,
        "stored at must be clamped near now, got {}",
        stored_at
    );
    // A far-future timestamp must not bypass the per-sender rate limit.
    for i in 1..crate::bus::BUS_RATE_PER_MIN {
        let (st, out) = send(i);
        assert_eq!(st, 200, "event {} resp is {}", i, out);
    }
    let (st, out) = send(crate::bus::BUS_RATE_PER_MIN);
    assert_ne!(
        st, 200,
        "event beyond the rate limit must be refused: {}",
        out
    );
    assert!(
        out["error"].as_str().unwrap_or("").contains("rate limit"),
        "unexpected error: {}",
        out
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn pair_auto_refuses_removed_machine_id() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_autopair_rm_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let mut settings = config::load_settings();
    settings.auto_pair = true;
    settings.removed_peers = vec!["removed-machine-id".to_string()];
    config::save_settings(&settings).unwrap();
    let ctl = Control::start();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
        let _ = read_http_request(&mut s, 64 * 1024);
        let snap = json!({
            "machine_id": "removed-machine-id",
            "beacon_id": "bd-new-beacon-1234",
            "machine_name": "RENAMED-PC"
        })
        .to_string();
        write_http(&mut s, 200, "application/json", &snap);
    });
    let addr = format!("127.0.0.1:{}", port);
    let body = json!({
        "name": "RENAMED-PC",
        "beacon_id": "bd-new-beacon-1234",
        "addr": addr,
        "key_hex": ""
    })
    .to_string();
    let (st, out) = ctl.handle_pair_auto(&body, "127.0.0.1");
    assert_eq!(st, 403, "resp is {}", out);
    assert!(
        out["error"].as_str().unwrap_or("").contains("removed"),
        "unexpected error: {}",
        out
    );
    let _ = server.join();
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn task_and_memory_flow_via_handlers() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_autopilot_mem_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    // Memory: add -> read -> search.
    let r = ctl.handle_memory_add("decision", "proj-a", "use one lock", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["note"]["kind"], "decision");
    assert_eq!(r["note"]["from"], "pc-a/a1");
    let r = ctl.handle_memory_read(Some("proj-a"), None, 0);
    assert_eq!(r["notes"].as_array().unwrap().len(), 1);
    let r = ctl.handle_memory_search("LOCK", None, 0);
    assert_eq!(r["notes"].as_array().unwrap().len(), 1);
    // Task: add -> next claims for a logged-in route account -> done.
    let r = ctl.handle_task_add("ship feature", "detail here", "proj-a", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["task"]["status"], "pending");
    let id = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_list(Some("pending"), None);
    assert_eq!(r["pending"], 1);
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["account"], "a1");
    assert_eq!(r["task"]["status"], "claimed");
    let r = ctl.handle_task_done(&id, "done ok");
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["task"]["status"], "done");
    assert_eq!(r["task"]["result"], "done ok");
    // Nothing pending left: next returns a null task.
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert!(r["task"].is_null());
    // Empty title is refused with ok=false.
    let r = ctl.handle_task_add("   ", "", "", None);
    assert_eq!(r["ok"], false, "resp is {}", r);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn task_routing_uses_usage_skips_brain_and_checks_owner() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_routing_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    let mut routes = test_routes();
    routes.accounts[0].tokens_today = 900;
    routes.accounts[1].tokens_today = 100;
    routes.accounts[2].logged_in = false;
    ctl.set_routes(routes);
    let r = ctl.handle_task_add("route me", "", "proj-r", None);
    let id = r["task"]["id"].as_str().unwrap().to_string();
    // Lowest token use today wins over the lowest slot.
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["account"], "a2");
    assert!(r["why"].as_str().unwrap().contains("100 tokens"));
    // A worker cannot close another worker's task; the owner can.
    let r = ctl.handle_task_done_from(&id, "wrong worker", Some(0));
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("belongs to a2"));
    let r = ctl.handle_task_done_from(&id, "done by owner", Some(1));
    assert_eq!(r["ok"], true, "resp is {}", r);
    // With the brain on a2, auto routing skips a2 and picks a1.
    ctl.set_brain_status(json!({"ok": true, "enabled": true, "account": 1}));
    let mut routes = test_routes();
    routes.accounts[0].tokens_today = 900;
    routes.accounts[1].tokens_today = 100;
    routes.accounts[2].logged_in = false;
    ctl.set_routes(routes);
    let r = ctl.handle_task_add("route me again", "", "proj-r", None);
    let id = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["account"], "a1");
    // The brain may close any task; turn the brain off to test claim rules.
    ctl.set_brain_status(json!({"ok": true, "enabled": false}));
    let r = ctl.handle_task_done(&id, "ok");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_add("claim me", "", "", None);
    let id2 = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_claim(&id2, "a3");
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("not logged in"));
    let r = ctl.handle_task_claim(&id2, "a9");
    assert_eq!(r["ok"], false, "resp is {}", r);
    let mut routes = test_routes();
    routes.accounts[0].working = true;
    ctl.set_routes(routes);
    let r = ctl.handle_task_claim(&id2, "a1");
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("busy"));
    let r = ctl.handle_task_claim(&id2, "a2");
    assert_eq!(r["ok"], true, "resp is {}", r);
    // Task events are mirrored on the bus.
    let evs = ctl.handle_bus_read(Some("tasks"), 0, 0);
    let n = evs["events"].as_array().unwrap().len();
    assert!(n >= 3, "expected task mirrors, got {} events", n);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn memory_rm_prune_and_bus_mirror() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_memhyg_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let a = ctl.handle_memory_add("status", "p", "first status", Some(0));
    let _b = ctl.handle_memory_add("status", "p", "second status", Some(0));
    let _c = ctl.handle_memory_add("decision", "p", "keep this decision", Some(0));
    let aid = a["note"]["id"].as_str().unwrap().to_string();
    // Prune status notes to the newest one.
    let r = ctl.handle_memory_prune(Some("status"), 1);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["removed"], 1);
    let r = ctl.handle_memory_read(Some("p"), Some("status"), 0);
    assert_eq!(r["notes"].as_array().unwrap().len(), 1);
    // Remove the remaining status note by id (the old id is gone).
    let r = ctl.handle_memory_remove(&aid);
    assert_eq!(r["ok"], false, "resp is {}", r);
    let left = ctl.handle_memory_read(Some("p"), Some("status"), 0);
    let sid = left["notes"][0]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_memory_remove(&sid);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_memory_read(Some("p"), None, 0);
    assert_eq!(r["notes"].as_array().unwrap().len(), 1);
    assert_eq!(r["notes"][0]["kind"], "decision");
    // Memory events are mirrored on the bus.
    let evs = ctl.handle_bus_read(Some("memory"), 0, 0);
    assert!(!evs["events"].as_array().unwrap().is_empty());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn xpc_bus_pull_and_coordinator_lease() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_xpc_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    // Remote pull returns events after since.
    assert_eq!(ctl.handle_bus_post("build", "one", None)["ok"], true);
    assert_eq!(ctl.handle_bus_post("build", "two", Some(0))["ok"], true);
    let r = ctl.handle_remote_bus_pull("PC-B", "{\"since\":0}");
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["events"].as_array().unwrap().len(), 2);
    assert_eq!(r["head"], 2);
    let r = ctl.handle_remote_bus_pull("PC-B", "{\"since\":1}");
    assert_eq!(r["events"].as_array().unwrap().len(), 1);
    // Coord: claim, conflict, status, release.
    let r = ctl.handle_coord("claim", Some("linux/a1"), Some(60_000), None);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["lease"]["owner"], "linux/a1");
    let r = ctl.handle_coord("claim", Some("windows/a2"), Some(60_000), None);
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("held by linux/a1"),
        "resp is {}",
        r
    );
    let r = ctl.handle_coord("status", None, None, None);
    assert_eq!(r["ok"], true);
    assert_eq!(r["active"], true);
    assert_eq!(r["lease"]["owner"], "linux/a1");
    let r = ctl.handle_coord("release", Some("linux/a1"), None, None);
    assert_eq!(r["released"], true, "resp is {}", r);
    let r = ctl.handle_coord("status", None, None, None);
    assert_eq!(r["active"], false);
    // A remote /bus event on topic coordinator with a later expiry moves the lease.
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let future = now_ms() + 600_000;
    let text = json!({"owner": "PC-B/a1", "until_ms": future}).to_string();
    let body = json!({
        "id": "ev-coord-1",
        "topic": "coordinator",
        "from": "a1",
        "text": text,
        "at": now_ms()
    })
    .to_string();
    let ts = now_ms();
    let headers = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/bus",
        ts,
        "n-coord-1",
        &body,
    );
    let (st, out) = ctl.handle_fleet_post("/bus", &headers, &body);
    assert_eq!(st, 200, "resp is {}", out);
    let r = ctl.handle_coord("status", None, None, None);
    assert_eq!(r["active"], true, "resp is {}", r);
    assert_eq!(r["lease"]["owner"], "PC-B/a1");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn mesh_send_handler_stores_note_and_refuses_bad_targets() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_mesh_send_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let r = ctl.handle_mesh_send("kilo", "line one\nline two", Some("opencode"));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["event"]["topic"], "agent.kilo");
    assert!(
        r["event"]["from"]
            .as_str()
            .unwrap_or("")
            .ends_with("/opencode")
    );
    assert!(!r["event"]["text"].as_str().unwrap_or("").contains('\n'));
    assert_eq!(r["pushed"].as_array().map(|a| a.len()), Some(0));
    let msgs = crate::agent_mesh::messages_for("kilo", 0);
    assert_eq!(msgs.len(), 1, "msgs: {:?}", msgs);
    assert_eq!(msgs[0].from_alias, "opencode");
    assert!(msgs[0].text.contains("line one line two"));
    let bad = ctl.handle_mesh_send("desktop", "hello", Some("kilo"));
    assert_eq!(bad["ok"], false, "resp is {}", bad);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn remote_worker_send_requires_agent_trust_cleans_and_rate_limits() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_worker_send_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
    let body = json!({"target": "kilo", "text": "run\nthe tests"}).to_string();
    let send = |nonce: &str, body: &str| -> (u16, Value) {
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/worker-send",
            ts,
            nonce,
            body,
        );
        ctl.handle_fleet_post("/worker-send", &headers, body)
    };
    // Passive `messages` trust cannot queue remote worker jobs.
    let (st, out) = send("n-worker-0", &body);
    assert_eq!(st, 403, "resp is {}", out);
    assert_eq!(out["forbidden"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("remote worker jobs need trust agent"),
        "resp is {}",
        out
    );
    assert!(crate::worker_queue::pending().is_empty());
    // Agent trust accepts the job and keeps it cleaned on one line.
    peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
    let (st, out) = send("n-worker-1", &body);
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["ok"], true);
    assert_eq!(out["job"]["target"], "kilo");
    assert_eq!(out["job"]["text"], "run the tests");
    assert_eq!(crate::worker_queue::pending().len(), 1);
    // Freebuff remains refused by the worker queue itself.
    let fb = json!({"target": "freebuff", "text": "hello"}).to_string();
    let (st, out) = send("n-worker-fb", &fb);
    assert_eq!(st, 400, "resp is {}", out);
    assert_eq!(out["ok"], false);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("Freebuff is human-started only")
    );
    // The rate limit caps arrivals per peer per minute. Two requests were
    // already counted (one accepted, one Freebuff refusal).
    for i in 1..REMOTE_WORKER_PER_MIN - 1 {
        let (st, out) = send(&format!("n-worker-{}", i + 10), &body);
        assert_eq!(st, 200, "req {} resp is {}", i, out);
    }
    let (st, out) = send("n-worker-final", &body);
    assert_eq!(st, 429, "resp is {}", out);
    assert_eq!(out["rate_limited"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("at most 20 remote worker jobs"),
        "resp is {}",
        out
    );
    // Local `/ctl/worker-send` enqueues without a peer, and unknown peers fail.
    let local = ctl.handle_worker_send("kilo", "local job", None);
    assert_eq!(local["ok"], true, "resp is {}", local);
    assert_eq!(local["job"]["target"], "kilo");
    let missing = ctl.handle_worker_send("kilo", "hello", Some("PC-Z"));
    assert_eq!(missing["ok"], false, "resp is {}", missing);
    assert!(
        missing["error"]
            .as_str()
            .unwrap_or("")
            .contains("unknown paired peer")
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn remote_worker_list_and_cancel_require_trust_and_rate_limit() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_worker_admin_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let now = now_ms();
    let first = crate::worker_queue::enqueue("kilo", "first remote job", now).unwrap();
    let _secret =
        crate::worker_queue::enqueue("kilo", "Bearer sk-secret123 api_key=abc123", now + 1)
            .unwrap();
    let long =
        crate::worker_queue::enqueue("opencode", &format!("{}TAILMARK", "x".repeat(260)), now + 2)
            .unwrap();
    save_test_peer("PC-B", &TEST_PEER_KEY);
    peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
    let mut seq = 0usize;
    let mut post = |path: &str, body: &str| -> (u16, Value) {
        seq += 1;
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            path,
            now_ms(),
            &format!("n-admin-{}", seq),
            body,
        );
        ctl.handle_fleet_post(path, &headers, body)
    };
    // Passive messages trust cannot read or cancel remote worker jobs.
    let (st, out) = post("/worker-list", "{}");
    assert_eq!(st, 403, "resp is {}", out);
    assert_eq!(out["forbidden"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("remote worker status needs trust agent"),
        "resp is {}",
        out
    );
    let (st, out) = post("/worker-cancel", &json!({"id": &_secret.id}).to_string());
    assert_eq!(st, 403, "resp is {}", out);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("remote worker cancel needs trust agent"),
        "resp is {}",
        out
    );
    assert!(
        crate::worker_queue::pending()
            .iter()
            .any(|j| j.id == _secret.id)
    );
    // Unsigned requests are refused before trust checks.
    let (st, _) = ctl.handle_fleet_post("/worker-list", &HashMap::new(), "{}");
    assert_eq!(st, 403);
    let (st, _) = ctl.handle_fleet_post("/worker-cancel", &HashMap::new(), "{}");
    assert_eq!(st, 403);
    // Agent trust returns newest jobs first with short, redacted previews.
    peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
    let (st, out) = post("/worker-list", "{}");
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["ok"], true);
    assert_eq!(out["pending"], 3);
    assert_eq!(out["total"], 3);
    assert_eq!(out["truncated"], false);
    let jobs = out["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    assert_eq!(jobs[0]["id"], long.id.as_str());
    let preview = jobs[0]["text"].as_str().unwrap();
    assert!(preview.chars().count() <= REMOTE_WORKER_PREVIEW_CHARS);
    assert!(!preview.contains("TAILMARK"));
    let listed = out.to_string();
    assert!(
        !listed.contains("sk-secret123"),
        "secret leaked: {}",
        listed
    );
    assert!(!listed.contains("abc123"), "api key leaked: {}", listed);
    // The snapshot is bounded to the newest 20 jobs.
    let mut last_id = String::new();
    for i in 0..20 {
        let j =
            crate::worker_queue::enqueue("kilo", &format!("bulk job {}", i), now + 10 + i).unwrap();
        last_id = j.id;
    }
    let (st, out) = post("/worker-list", "{}");
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["pending"], 23);
    assert_eq!(out["total"], 23);
    assert_eq!(out["truncated"], true);
    let jobs = out["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), REMOTE_WORKER_LIST_MAX);
    assert_eq!(jobs[0]["id"], last_id.as_str());
    // Remote cancel works once for a pending job.
    let (st, out) = post("/worker-cancel", &json!({"id": &last_id}).to_string());
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["ok"], true);
    assert_eq!(out["cancelled"], true);
    assert_eq!(out["id"], last_id.as_str());
    let (st, out) = post("/worker-cancel", &json!({"id": &last_id}).to_string());
    assert_eq!(st, 400, "resp is {}", out);
    assert_eq!(out["ok"], false);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("no pending worker job"),
        "resp is {}",
        out
    );
    assert!(
        !crate::worker_queue::pending()
            .iter()
            .any(|j| j.id == last_id)
    );
    // Bad bodies and bad ids are refused.
    let (st, out) = post("/worker-cancel", "not json");
    assert_eq!(st, 400, "resp is {}", out);
    let (st, out) = post("/worker-cancel", "{}");
    assert_eq!(st, 400, "resp is {}", out);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("missing worker job id")
    );
    let (st, out) = post("/worker-cancel", r#"{"id":"../bad"}"#);
    assert_eq!(st, 400, "resp is {}", out);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("bad worker job id")
    );
    // Status/cancel share a 30/min admin limit; worker-send keeps its own.
    let mut accepted = 0usize;
    let mut limited = false;
    for _ in 0..40 {
        let (st, out) = post("/worker-list", "{}");
        if st == 200 {
            accepted += 1;
        } else {
            assert_eq!(st, 429, "resp is {}", out);
            assert_eq!(out["rate_limited"], true);
            assert!(
                out["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("at most 30 remote worker admin requests"),
                "resp is {}",
                out
            );
            limited = true;
            break;
        }
    }
    assert!(limited, "admin limiter never triggered");
    assert!(accepted <= REMOTE_WORKER_ADMIN_PER_MIN);
    let (st, out) = post(
        "/worker-send",
        &json!({"target": "kilo", "text": "still allowed"}).to_string(),
    );
    assert_eq!(st, 200, "resp is {}", out);
    // Local /ctl forms work directly; unknown peers fail cleanly.
    let local = ctl.handle_worker_list(None);
    assert_eq!(local["ok"], true, "resp is {}", local);
    assert_eq!(local["truncated"], true);
    let c = ctl.handle_worker_cancel(&first.id, None);
    assert_eq!(c["ok"], true, "resp is {}", c);
    assert_eq!(c["cancelled"], true);
    let c = ctl.handle_worker_cancel(&first.id, None);
    assert_eq!(c["ok"], false);
    let c = ctl.handle_worker_cancel("   ", None);
    assert_eq!(c["ok"], false);
    let missing = ctl.handle_worker_list(Some("PC-Z"));
    assert_eq!(missing["ok"], false);
    assert!(
        missing["error"]
            .as_str()
            .unwrap_or("")
            .contains("unknown paired peer")
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn worker_admin_proxy_signs_peer_requests_and_maps_trust() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_worker_proxy_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let mut reqs = Vec::new();
        for (i, path) in ["/worker-list", "/worker-cancel"].iter().enumerate() {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            let body = if i == 0 {
                r#"{"ok":true,"pending":0,"total":0,"jobs":[],"truncated":false}"#
            } else {
                r#"{"ok":true,"cancelled":true,"id":"w1-1"}"#
            };
            write_http(&mut s, 200, "application/json", body);
            assert_eq!(req.path, *path);
            reqs.push(req);
        }
        reqs
    });
    let mut routes = test_routes();
    routes.peers.push(RoutePeer {
        addr: format!("127.0.0.1:{}", port),
        name: "PC-B".into(),
        hostname: "pc-b".into(),
        ok: true,
        accounts: Vec::new(),
    });
    ctl.set_routes(routes);
    // Messages trust stays local-only and never opens a socket.
    peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
    let out = ctl.handle_worker_list(Some("PC-B"));
    assert_eq!(out["ok"], false);
    assert_eq!(out["forbidden"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("remote worker status needs trust agent")
    );
    peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
    let out = ctl.handle_worker_list(Some("PC-B"));
    assert_eq!(out["ok"], true, "resp is {}", out);
    assert_eq!(out["peer"], "PC-B");
    let out = ctl.handle_worker_cancel("w1-1", Some("PC-B"));
    assert_eq!(out["ok"], true, "resp is {}", out);
    assert_eq!(out["cancelled"], true);
    assert_eq!(out["peer"], "PC-B");
    let reqs = server.join().unwrap();
    assert!(captured_signed_ok(&reqs[0], "pc-a", &TEST_PEER_KEY));
    assert!(captured_signed_ok(&reqs[1], "pc-a", &TEST_PEER_KEY));
    let b0: Value = serde_json::from_str(&reqs[0].body).unwrap();
    assert_eq!(b0, json!({}));
    let b1: Value = serde_json::from_str(&reqs[1].body).unwrap();
    assert_eq!(b1["id"], "w1-1");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn mesh_outbox_flush_keeps_on_no_peer_or_failure_and_pushes_signed_bus() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_mesh_outbox_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let ev = crate::agent_mesh::send("kilo", "opencode", "offline note", now_ms()).unwrap();
    crate::agent_mesh::outbox_enqueue(&ev).unwrap();
    // No paired peers: pulling leaves the entry queued.
    let _ = ctl.handle_bus_pull(None);
    assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
    // A paired peer that is unreachable keeps the entry for retry.
    save_test_peer("PC-C", &[7u8; 32]);
    let dead = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let dead_port = dead.local_addr().unwrap().port();
    drop(dead);
    let mut routes = test_routes();
    routes.peers.push(RoutePeer {
        addr: format!("127.0.0.1:{}", dead_port),
        name: "PC-C".into(),
        hostname: "pc-c".into(),
        ok: false,
        accounts: Vec::new(),
    });
    ctl.set_routes(routes);
    let out = ctl.flush_mesh_outbox();
    assert_eq!(out["ok"], true, "resp is {}", out);
    assert_eq!(out["flushed"], 0);
    assert_eq!(out["kept"], 1);
    assert!(!out["errors"].as_array().unwrap().is_empty());
    assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
    // A reachable peer gets the push, but a second paired peer with no
    // route keeps the entry queued.
    save_test_peer("PC-B", &TEST_PEER_KEY);
    save_test_peer("PC-D", &[8u8; 32]);
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let mut reqs = Vec::new();
        for body in [
            r#"{"ok":true,"seq":1,"id":"x"}"#,
            r#"{"ok":true,"seq":2,"id":"x"}"#,
            r#"{"ok":true,"events":[],"head":0}"#,
        ] {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_millis(3000)));
            let req = read_http_request(&mut s, 64 * 1024).unwrap();
            write_http(&mut s, 200, "application/json", body);
            reqs.push(req);
        }
        reqs
    });
    let mut routes = test_routes();
    routes.peers.push(RoutePeer {
        addr: format!("127.0.0.1:{}", port),
        name: "PC-B".into(),
        hostname: "pc-b".into(),
        ok: true,
        accounts: Vec::new(),
    });
    ctl.set_routes(routes);
    let partial = ctl.flush_mesh_outbox();
    assert_eq!(partial["ok"], true, "resp is {}", partial);
    assert_eq!(
        partial["flushed"], 0,
        "missing-route peer must keep the entry"
    );
    assert_eq!(partial["kept"], 1);
    assert_eq!(crate::agent_mesh::outbox_pending().len(), 1);
    // Remove the unreachable and route-less peers; now the only paired peer
    // accepts, so the next pull flushes the outbox and removes the entry.
    let mut list = peers::load_peers();
    peers::remove_peer(&mut list, "PC-C");
    peers::remove_peer(&mut list, "PC-D");
    peers::save_peers(&list).unwrap();
    let pulled = ctl.handle_bus_pull(None);
    assert_eq!(pulled["ok"], true, "resp is {}", pulled);
    assert!(crate::agent_mesh::outbox_pending().is_empty());
    let reqs = server.join().unwrap();
    assert_eq!(reqs.len(), 3, "partial push, retry push, then bus pull");
    assert_eq!(reqs[0].path, "/bus");
    assert_eq!(reqs[1].path, "/bus");
    assert_eq!(reqs[2].path, "/bus-pull");
    assert!(captured_signed_ok(&reqs[0], "pc-a", &TEST_PEER_KEY));
    assert!(captured_signed_ok(&reqs[1], "pc-a", &TEST_PEER_KEY));
    let sent: Value = serde_json::from_str(&reqs[0].body).unwrap();
    assert_eq!(sent["id"], ev.id.as_str());
    assert_eq!(sent["topic"], "agent.opencode");
    assert_eq!(sent["from"], "kilo");
    assert_eq!(sent["text"], "offline note");
    assert_eq!(sent["at"], ev.at);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn remote_task_board_sync_trust_conflict_and_assign_rate_limit() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_board_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    let t0 = now_ms();
    let r = ctl.handle_task_add("local task", "", "proj-l", None);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let local_id = r["task"]["id"].as_str().unwrap().to_string();
    let task_event = |id: &str, status: &str, updated: i64| -> String {
        json!({
            "v": 1,
            "home": "PC-B",
            "id": id,
            "title": format!("Remote {}", id),
            "status": status,
            "account": if status == "claimed" { "a2" } else { "" },
            "priority": "normal",
            "tries": if status == "pending" { 0 } else { 1 },
            "created_at": t0 - 1_000,
            "updated_at": updated,
            "deleted": false,
        })
        .to_string()
    };
    let send_bus = |event_id: &str, topic: &str, text: &str, nonce: &str| -> (u16, Value) {
        let body = json!({
            "id": event_id,
            "topic": topic,
            "from": "tasks",
            "text": text,
            "at": now_ms(),
        })
        .to_string();
        let ts = now_ms();
        let headers = signed_headers("PC-B", &TEST_PEER_KEY, "POST", "/bus", ts, nonce, &body);
        ctl.handle_fleet_post("/bus", &headers, &body)
    };

    // A signed agent-trust task-board event lands as one remote row.
    let b1 = task_event("b1", "pending", t0);
    let (st, out) = send_bus(
        "ev-board-1",
        crate::autonomy::TASK_BOARD_TOPIC,
        &b1,
        "n-board-1",
    );
    assert_eq!(st, 200, "resp is {}", out);
    // Duplicate event id is accepted once and ignored (no second row).
    let (st, out) = send_bus(
        "ev-board-1",
        crate::autonomy::TASK_BOARD_TOPIC,
        &b1,
        "n-board-2",
    );
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["duplicate"], true);
    // An event claiming another home PC is refused by the side-effect rule.
    let forged = task_event("b1", "failed", t0 + 5_000).replace("PC-B", "PC-C");
    let (st, out) = send_bus(
        "ev-board-2",
        crate::autonomy::TASK_BOARD_TOPIC,
        &forged,
        "n-board-3",
    );
    assert_eq!(st, 200, "resp is {}", out);
    // Older state from the home PC does not replace the newer cached row.
    let older = task_event("b1", "failed", t0 - 500);
    let (st, out) = send_bus(
        "ev-board-3",
        crate::autonomy::TASK_BOARD_TOPIC,
        &older,
        "n-board-4",
    );
    assert_eq!(st, 200, "resp is {}", out);

    let snap = ctl.handle_task_board(false);
    let waiting = snap["columns"]["waiting"].as_array().unwrap();
    let local_row = waiting
        .iter()
        .find(|r| r["id"] == local_id.as_str())
        .unwrap();
    assert_eq!(local_row["home"], "pc-a");
    assert_eq!(local_row["remote"], false);
    let remote_rows: Vec<&Value> = waiting.iter().filter(|r| r["id"] == "b1").collect();
    assert_eq!(remote_rows.len(), 1, "remote row must appear once");
    assert_eq!(remote_rows[0]["home"], "PC-B");
    assert_eq!(remote_rows[0]["remote"], true);
    assert!(
        !waiting
            .iter()
            .any(|r| r["id"] == "b1" && r["home"] == "PC-C")
    );
    // A newer state moves the remote task to RUNNING on this PC's board.
    let claimed = task_event("b1", "claimed", t0 + 1_000);
    let (st, out) = send_bus(
        "ev-board-4",
        crate::autonomy::TASK_BOARD_TOPIC,
        &claimed,
        "n-board-5",
    );
    assert_eq!(st, 200, "resp is {}", out);
    let snap = ctl.handle_task_board(false);
    assert!(
        snap["columns"]["running"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "b1" && r["home"] == "PC-B" && r["worker"] == "PC-B/a2"),
        "resp is {}",
        snap
    );
    // A remote claim is merged into the same board/claims list.
    let claim_text = json!({
        "path": "src/board.rs",
        "owner": "PC-B/a1",
        "until_ms": now_ms() + 600_000,
    })
    .to_string();
    let (st, out) = send_bus("ev-claim-board", "claims", &claim_text, "n-board-6");
    assert_eq!(st, 200, "resp is {}", out);
    let snap = ctl.handle_task_board(false);
    assert!(
        snap["claims"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["path"] == "src/board.rs" && c["owner"] == "PC-B/a1"),
        "resp is {}",
        snap
    );

    // `messages` trust is passive: task-board side effects and remote
    // assign are both refused with 403.
    peers::set_trust("PC-B", peers::TrustLevel::Messages).unwrap();
    let b2 = task_event("b2", "pending", t0);
    let (st, out) = send_bus(
        "ev-board-5",
        crate::autonomy::TASK_BOARD_TOPIC,
        &b2,
        "n-board-7",
    );
    assert_eq!(st, 200, "resp is {}", out);
    let snap = ctl.handle_task_board(false);
    assert!(
        !snap["columns"]["waiting"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "b2")
    );
    let assign_body = json!({"id": local_id, "worker": "pc-a/a1"}).to_string();
    let ts = now_ms();
    let headers = signed_headers(
        "PC-B",
        &TEST_PEER_KEY,
        "POST",
        "/task-assign",
        ts,
        "n-assign-trust",
        &assign_body,
    );
    let (st, out) = ctl.handle_fleet_post("/task-assign", &headers, &assign_body);
    assert_eq!(st, 403, "resp is {}", out);
    assert_eq!(out["forbidden"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("remote task assign needs trust agent"),
        "resp is {}",
        out
    );

    // With agent trust, a signed remote assign claims a local home task.
    peers::set_trust("PC-B", peers::TrustLevel::Agent).unwrap();
    let send_assign = |nonce: &str| -> (u16, Value) {
        let ts = now_ms();
        let headers = signed_headers(
            "PC-B",
            &TEST_PEER_KEY,
            "POST",
            "/task-assign",
            ts,
            nonce,
            &assign_body,
        );
        ctl.handle_fleet_post("/task-assign", &headers, &assign_body)
    };
    let (st, out) = send_assign("n-assign-0");
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["ok"], true);
    assert_eq!(out["task"]["status"], "claimed");
    assert_eq!(out["task"]["account"], "a1");
    assert_eq!(out["home"], "pc-a");
    let snap = ctl.handle_task_board(false);
    assert!(
        snap["columns"]["running"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == local_id.as_str() && r["worker"] == "pc-a/a1"),
        "resp is {}",
        snap
    );
    // The remaining 9 requests in the minute are handled (task is already
    // claimed, so 400); the 11th is refused with 429 rate_limited.
    for i in 1..REMOTE_TASK_PER_MIN {
        let (st, out) = send_assign(&format!("n-assign-{}", i));
        assert_eq!(st, 400, "req {} resp is {}", i, out);
    }
    let (st, out) = send_assign("n-assign-final");
    assert_eq!(st, 429, "resp is {}", out);
    assert_eq!(out["rate_limited"], true);
    assert!(
        out["error"]
            .as_str()
            .unwrap_or("")
            .contains("at most 10 remote task assigns"),
        "resp is {}",
        out
    );
    // Local assign to an unknown peer fails cleanly.
    let r = ctl.handle_task_assign("missing-task", "PC-Z/a1");
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("unknown paired peer")
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn remote_task_board_bus_keeps_json_on_long_and_secret_tasks_and_replays_claims() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_board_bus_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    save_test_peer("PC-B", &TEST_PEER_KEY);
    save_test_peer("PC-C", &[8u8; 32]);
    peers::set_trust("PC-C", peers::TrustLevel::Messages).unwrap();
    let t0 = now_ms();
    let send_bus = |peer: &str,
                    key: &[u8; 32],
                    event_id: &str,
                    topic: &str,
                    text: &str,
                    nonce: &str|
     -> (u16, Value) {
        let body = json!({
            "id": event_id,
            "topic": topic,
            "from": "tasks",
            "text": text,
            "at": now_ms(),
        })
        .to_string();
        let ts = now_ms();
        let headers = signed_headers(peer, key, "POST", "/bus", ts, nonce, &body);
        ctl.handle_fleet_post("/bus", &headers, &body)
    };
    let long = json!({
        "v": 1,
        "home": "PC-B",
        "id": "b-long",
        "title": format!("reset password: hunter2 {}", "Título ".repeat(40)),
        "status": "failed",
        "priority": "normal",
        "result": format!(
            "password: hunter2 {} \"quoted\" {}",
            "é".repeat(300),
            "z".repeat(1_800)
        ),
        "check": "é".repeat(400),
        "created_at": t0 - 1_000,
        "updated_at": t0,
        "deleted": false,
    })
    .to_string();
    let (st, out) = send_bus(
        "PC-B",
        &TEST_PEER_KEY,
        "ev-long",
        crate::autonomy::TASK_BOARD_TOPIC,
        &long,
        "n-long-1",
    );
    assert_eq!(st, 200, "resp is {}", out);
    assert!(
        !out.to_string().contains("bad task board event JSON"),
        "resp is {}",
        out
    );
    let bus = ctl.handle_bus_read(Some("task-board"), 0, 0);
    let stored = bus["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == "ev-long")
        .unwrap();
    let stored_text = stored["text"].as_str().unwrap();
    assert!(
        stored_text.len() <= crate::autonomy::MAX_TASK_EVENT_BYTES,
        "stored len {}",
        stored_text.len()
    );
    assert!(stored_text.len() < crate::bus::MAX_BUS_TEXT);
    assert!(!stored_text.contains("hunter2"), "{}", stored_text);
    let parsed: crate::autonomy::TaskBoardEvent = serde_json::from_str(stored_text).unwrap();
    assert!(parsed.title.contains("[redacted]"), "{}", parsed.title);
    let snap = ctl.handle_task_board(false);
    let row = snap["columns"]["needs_you"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "b-long")
        .expect("long remote task must reach the board");
    assert_eq!(row["home"], "PC-B");
    assert!(
        row["title"].as_str().unwrap().contains("[redacted]"),
        "resp is {}",
        row
    );
    assert!(row["result"].as_str().unwrap().len() <= crate::autonomy::REMOTE_RESULT_CHARS);
    assert!(!row["result"].as_str().unwrap().contains("hunter2"));

    // A messages-trust event stored once is applied when the human later
    // upgrades the peer and the same event id arrives again.
    let up = json!({
        "v": 1,
        "home": "PC-C",
        "id": "b-up",
        "title": "Upgrade task",
        "status": "pending",
        "priority": "normal",
        "created_at": t0 - 1_000,
        "updated_at": t0,
        "deleted": false,
    })
    .to_string();
    let (st, out) = send_bus(
        "PC-C",
        &[8u8; 32],
        "ev-up",
        crate::autonomy::TASK_BOARD_TOPIC,
        &up,
        "n-up-1",
    );
    assert_eq!(st, 200, "resp is {}", out);
    let snap = ctl.handle_task_board(false);
    assert!(
        !snap["columns"]["waiting"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "b-up")
    );
    peers::set_trust("PC-C", peers::TrustLevel::Agent).unwrap();
    let (st, out) = send_bus(
        "PC-C",
        &[8u8; 32],
        "ev-up",
        crate::autonomy::TASK_BOARD_TOPIC,
        &up,
        "n-up-2",
    );
    assert_eq!(st, 200, "resp is {}", out);
    assert_eq!(out["duplicate"], true, "resp is {}", out);
    let snap = ctl.handle_task_board(false);
    assert!(
        snap["columns"]["waiting"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == "b-up" && r["home"] == "PC-C"),
        "resp is {}",
        snap
    );

    // A remote claim is rebuilt from the local bus after a restart and
    // blocks a local claim before any new push arrives.
    let claim = json!({
        "path": "src/bus_claim.rs",
        "owner": "PC-B/a1",
        "until_ms": now_ms() + 600_000,
    })
    .to_string();
    let (st, out) = send_bus(
        "PC-B",
        &TEST_PEER_KEY,
        "ev-claim-bus",
        "claims",
        &claim,
        "n-claim-bus",
    );
    assert_eq!(st, 200, "resp is {}", out);
    drop(ctl);
    let ctl2 = Control::start();
    let claims = ctl2.active_claims(now_ms());
    assert!(
        claims
            .iter()
            .any(|c| c.path == "src/bus_claim.rs" && c.owner == "PC-B/a1"),
        "claims are {:?}",
        claims
    );
    let r = ctl2.handle_claim("src/bus_claim.rs", Some("pc-a/a2"), "", None);
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("claimed by PC-B/a1 on another PC"),
        "resp is {}",
        r
    );
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn claim_flow_blocks_other_owner_and_releases() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_claim_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    // First owner claims the path.
    let r = ctl.handle_claim("src/app.rs", Some("linux/a1"), "layout", Some(60_000));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["claim"]["path"], "src/app.rs");
    assert_eq!(r["claim"]["owner"], "linux/a1");
    // The list shows it.
    let r = ctl.handle_claims();
    assert_eq!(r["claims"].as_array().unwrap().len(), 1);
    assert_eq!(r["claims"][0]["owner"], "linux/a1");
    // A second owner is refused.
    let r = ctl.handle_claim("./src//app.rs", Some("windows/a2"), "", Some(60_000));
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("claimed by linux/a1"),
        "resp is {}",
        r
    );
    // Release by the wrong owner does nothing.
    let r = ctl.handle_claim_release("src/app.rs", Some("windows/a2"));
    assert_eq!(r["released"], false, "resp is {}", r);
    // Correct owner releases it.
    let r = ctl.handle_claim_release("src/app.rs", Some("linux/a1"));
    assert_eq!(r["released"], true, "resp is {}", r);
    assert!(ctl.handle_claims()["claims"].as_array().unwrap().is_empty());
    // Now the second owner can claim it.
    let r = ctl.handle_claim("src/app.rs", Some("windows/a2"), "", Some(60_000));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["claim"]["owner"], "windows/a2");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn redact_secrets_hides_common_secret_shapes() {
    let text = "token=abc123 password: hunter2 Authorization: Bearer abc.def.ghi \
                    key sk-abcdefghijklmnopqrstuvwx code 123456 mail a2 test";
    let out = redact_secrets(text);
    for leaked in [
        "abc123",
        "hunter2",
        "abc.def.ghi",
        "sk-abcdefghijklmnopqrstuvwx",
        "123456",
    ] {
        assert!(!out.contains(leaked), "{} leaked in {}", leaked, out);
    }
    assert!(out.contains("[redacted]"), "{}", out);
    assert!(out.contains("mail a2 test"), "normal text changed: {}", out);
    // Normal text and short words stay untouched.
    assert_eq!(
        redact_secrets("task done, 390 tests pass"),
        "task done, 390 tests pass"
    );
    assert_eq!(
        redact_secrets("see https://example.com/a?b=c"),
        "see https://example.com/a?b=c"
    );
    assert_eq!(redact_secrets("sk-short"), "sk-short");
}

#[test]
fn human_request_needs_explicit_true() {
    assert!(human_request(r#"{"human":true}"#));
    assert!(!human_request(r#"{"human":false}"#));
    assert!(!human_request("{}"));
    assert!(!human_request(""));
    assert!(!human_request("not json"));
}

#[test]
fn build_flow_create_dependency_verify_review_done() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_build_{}", std::process::id());
    let work = format!("{}/work", home);
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&work).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());

    let r = ctl.handle_build_create(
        "Loop",
        "build a thing",
        &work,
        "proj",
        "true",
        2,
        true,
        Some(0),
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let bid = r["build"]["id"].as_str().unwrap().to_string();
    let plan = r["task"]["id"].as_str().unwrap().to_string();
    assert_eq!(r["build"]["phase"], "plan");
    assert_eq!(r["task"]["stage"], "plan");
    // Finish the plan task.
    let r = ctl.handle_task_done(&plan, "planned");
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["task"]["status"], "done");
    // Add two build tasks; B waits for A.
    let r = ctl.handle_task_add_full(
        "A",
        "first",
        "proj",
        Some(0),
        "normal",
        &bid,
        "build",
        &work,
        "true",
        "",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let a = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_add_full(
        "B",
        "second",
        "proj",
        Some(0),
        "normal",
        &bid,
        "build",
        &work,
        "true",
        &a,
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let b = r["task"]["id"].as_str().unwrap().to_string();
    assert_eq!(r["task"]["depends_on"][0], a);
    assert_eq!(r["task"]["check_state"], "");
    // B cannot be claimed while A is open.
    let r = ctl.handle_task_claim(&b, "a1");
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("dependencies"));
    // task-next claims A for a1.
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["task"]["id"], a);
    // A closes with verify pending.
    let r = ctl.handle_task_done_from(&a, "built A", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["verify_pending"], true);
    assert_eq!(r["task"]["status"], "verifying");
    let r = ctl.handle_build_step();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["action"], "verified", "resp is {}", r);
    let r = ctl.handle_build_status(&bid);
    assert_eq!(r["progress"]["done"], 2, "resp is {}", r);
    assert_eq!(r["progress"]["pending"], 1, "resp is {}", r);
    assert_eq!(r["build"]["phase"], "work");
    // B is ready now.
    let r = ctl.handle_task_claim(&b, "a1");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_done_from(&b, "built B", Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_build_step();
    assert_eq!(r["action"], "verified", "resp is {}", r);
    assert!(
        r["events"].to_string().contains("review task"),
        "resp is {}",
        r
    );
    let review = crate::autopilot::list(None, None)
        .into_iter()
        .find(|t| t.build_id == bid && t.stage == "review")
        .expect("review task");
    let r = ctl.handle_task_claim(&review.id, "a2");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_done_from(&review.id, "looks good", Some(1));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["verify_pending"], true);
    let r = ctl.handle_build_step();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["action"], "verified", "resp is {}", r);
    let r = ctl.handle_build_status(&bid);
    assert_eq!(r["build"]["status"], "done", "resp is {}", r);
    assert_eq!(r["build"]["phase"], "done");
    assert_eq!(r["build"]["result"], "looks good");
    let r = ctl.handle_build_list(None);
    assert_eq!(r["builds"].as_array().unwrap().len(), 1);
    assert_eq!(r["builds"][0]["status"], "done");
    // Closing writes a report; the report endpoint returns it and refreshes it.
    let r = ctl.handle_build_report(&bid);
    assert_eq!(r["ok"], true, "resp is {}", r);
    let md = r["markdown"].as_str().unwrap_or("");
    assert!(md.contains("# Build: Loop"), "md is {}", md);
    assert!(md.contains("Verify and review evidence"), "md is {}", md);
    assert!(md.contains("looks good"), "md is {}", md);
    let report_path = r["path"].as_str().unwrap_or("");
    assert!(
        std::path::Path::new(report_path).exists(),
        "report path missing: {}",
        report_path
    );
    // Pause, resume, cancel on a second build.
    let r = ctl.handle_build_create("Two", "goal", &work, "proj", "", 1, false, Some(0));
    assert_eq!(r["ok"], true, "resp is {}", r);
    let bid2 = r["build"]["id"].as_str().unwrap().to_string();
    let plan2 = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_build_set(&bid2, "pause");
    assert_eq!(r["build"]["status"], "paused", "resp is {}", r);
    // A paused build's plan task is not handed out by task-next.
    let r = ctl.handle_task_next();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert!(r["task"].is_null(), "paused task was offered: {}", r);
    let r = ctl.handle_task_add_full(
        "New",
        "x",
        "proj",
        Some(0),
        "normal",
        &bid2,
        "build",
        &work,
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], false, "paused build accepted a task: {}", r);
    assert!(r["error"].as_str().unwrap().contains("paused"));
    let r = ctl.handle_build_set(&bid2, "resume");
    assert_eq!(r["build"]["status"], "active", "resp is {}", r);
    let r = ctl.handle_build_set(&bid2, "cancel");
    assert_eq!(r["build"]["status"], "cancelled", "resp is {}", r);
    let r = ctl.handle_build_report(&bid2);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert!(
        std::path::Path::new(r["path"].as_str().unwrap_or("")).exists(),
        "cancel report missing: {}",
        r
    );
    // a2a-build returns an error when no matching open message exists.
    let r = ctl.handle_a2a_build("20260101T000000.000000Z-missing", &work, "", 0, true);
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().is_some_and(|e| !e.is_empty()));
    // a2a-publish accepts a task or a build id.
    let r = ctl.handle_a2a_publish("no-such-task-or-build");
    assert_eq!(r["ok"], false, "resp is {}", r);
    // A finished build with no a2a source reports a clear error, not ok.
    let r = ctl.handle_a2a_publish(&bid2);
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .is_some_and(|e| e.contains("no a2a source")),
        "resp is {}",
        r
    );
    let r = ctl.handle_task_add_full(
        "New",
        "x",
        "proj",
        Some(0),
        "normal",
        &bid2,
        "build",
        &work,
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], false, "cancelled build accepted a task: {}", r);
    assert!(r["error"].as_str().unwrap().contains("only active"));
    let r = ctl.handle_task_reopen(&plan2);
    assert_eq!(r["ok"], false, "cancelled task reopened: {}", r);
    // Verify commands with dangerous patterns are refused at task add.
    let r = ctl.handle_task_add_full(
        "Unsafe",
        "x",
        "proj",
        Some(0),
        "normal",
        "",
        "",
        "",
        "git push origin main",
        "",
        "",
    );
    assert_eq!(r["ok"], false, "unsafe verify accepted: {}", r);
    assert!(r["error"].as_str().unwrap().contains("not allowed"));
    let r = ctl.handle_build_set("b-missing", "pause");
    assert_eq!(r["ok"], false, "resp is {}", r);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn build_step_verify_failure_reopens_task_with_output() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_build_fail_{}", std::process::id());
    let work = format!("{}/work", home);
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&work).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let r = ctl.handle_build_create(
        "Fail",
        "goal",
        &work,
        "proj",
        "echo bad-marker && false",
        1,
        false,
        Some(0),
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let bid = r["build"]["id"].as_str().unwrap().to_string();
    let plan = r["task"]["id"].as_str().unwrap().to_string();
    assert_eq!(ctl.handle_task_done(&plan, "planned")["ok"], true);
    let r = ctl.handle_task_add_full(
        "Broken",
        "fix it",
        "proj",
        Some(0),
        "normal",
        &bid,
        "build",
        &work,
        "echo bad-marker && false",
        "",
        "",
    );
    let tid = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_claim(&tid, "a1");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_done_from(&tid, "done", Some(0));
    assert_eq!(r["verify_pending"], true, "resp is {}", r);
    let r = ctl.handle_build_step();
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["action"], "verify_failed", "resp is {}", r);
    assert!(
        r["output"].as_str().unwrap().contains("bad-marker"),
        "resp is {}",
        r
    );
    let t = crate::autopilot::list(None, None)
        .into_iter()
        .find(|t| t.id == tid)
        .unwrap();
    assert_eq!(t.status, "pending");
    assert_eq!(t.check_state, "failed");
    assert!(t.check.contains("bad-marker"));
    assert_eq!(t.tries, 1);
    // Remove the failed check task so only a blocked task is pending.
    assert_eq!(ctl.handle_task_remove(&tid)["ok"], true);
    // A build task waiting on a missing task blocks dispatch with a clear error.
    let r = ctl.handle_task_add_full(
        "Blocked",
        "",
        "proj",
        Some(0),
        "normal",
        &bid,
        "build",
        &work,
        "",
        "t999missing",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_dispatch(None);
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("no ready pending task"),
        "resp is {}",
        r
    );
    // Unknown build and a2a handlers report clean errors.
    let r = ctl.handle_task_add_full(
        "Nope",
        "",
        "",
        None,
        "normal",
        "b-missing",
        "build",
        &work,
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("build not found"));
    let r = ctl.handle_a2a_import();
    assert!(r.get("ok").is_some(), "resp is {}", r);
    let r = ctl.handle_a2a_publish("t-missing");
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(r["error"].as_str().unwrap().contains("not found"));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn plan_block_refuses_buffdeck_build_writes_until_build_mode() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_plan_{}", std::process::id());
    let work = format!("{}/work", home);
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&work).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    assert!(
        !ctl.plan_blocked(),
        "PLAN gate starts clear (BUILD is the default)"
    );

    // PLAN on: build create and build/verify task writes are refused.
    ctl.set_plan_block(true);
    assert!(ctl.plan_blocked());
    let r = ctl.handle_build_create(
        "Plan guard",
        "goal",
        &work,
        "proj",
        "true",
        1,
        false,
        Some(0),
    );
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("PLAN mode is on"),
        "resp is {}",
        r
    );
    let r = ctl.handle_task_add_full(
        "T",
        "detail",
        "proj",
        Some(0),
        "normal",
        "b-missing",
        "build",
        &work,
        "true",
        "",
        "",
    );
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap_or("")
            .contains("PLAN mode is on"),
        "resp is {}",
        r
    );
    let r = ctl.handle_task_add_full(
        "Verify only",
        "detail",
        "proj",
        Some(0),
        "normal",
        "",
        "",
        "",
        "true",
        "",
        "",
    );
    assert_eq!(
        r["ok"], false,
        "verify task write is refused in PLAN: {}",
        r
    );
    // Plain task writes without a build or verify stay allowed.
    let r = ctl.handle_task_add_full(
        "Read-only note",
        "detail",
        "proj",
        Some(0),
        "normal",
        "",
        "",
        "",
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let plain = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_claim(&plain, "a1");
    assert_eq!(
        r["ok"], true,
        "plain task claim is not a build write: {}",
        r
    );
    let r = ctl.handle_task_list(None, None);
    assert_eq!(r["ok"], true, "read-only task list works in PLAN: {}", r);

    // BUILD clears the gate; the build and its tasks can be written again.
    ctl.set_plan_block(false);
    assert!(!ctl.plan_blocked());
    let r = ctl.handle_build_create(
        "Plan guard",
        "goal",
        &work,
        "proj",
        "true",
        1,
        false,
        Some(0),
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let bid = r["build"]["id"].as_str().unwrap().to_string();
    let plan = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_add_full(
        "Build task",
        "detail",
        "proj",
        Some(0),
        "normal",
        &bid,
        "build",
        &work,
        "true",
        "",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let tid = r["task"]["id"].as_str().unwrap().to_string();

    // PLAN on again: build task claim/reopen/remove, task done/fail, build
    // set, build step (verify runs) and a2a build are all refused.
    ctl.set_plan_block(true);
    for (name, r) in [
        ("claim", ctl.handle_task_claim(&tid, "a1")),
        ("reopen", ctl.handle_task_reopen(&tid)),
        ("remove", ctl.handle_task_remove(&tid)),
        ("done", ctl.handle_task_done(&tid, "done in plan")),
        (
            "fail",
            ctl.handle_task_fail_from(&tid, "failed in plan", None),
        ),
        ("build set", ctl.handle_build_set(&bid, "pause")),
        ("build step", ctl.handle_build_step()),
        ("task next", ctl.handle_task_next()),
        ("task dispatch", ctl.handle_task_dispatch(Some("a1"))),
        (
            "a2a build",
            ctl.handle_a2a_build("t-missing", &work, "true", 0, false),
        ),
    ] {
        assert_eq!(r["ok"], false, "{name} must be refused in PLAN: {r}");
        assert!(
            r["error"]
                .as_str()
                .unwrap_or("")
                .contains("PLAN mode is on"),
            "{name} must report the PLAN gate: {r}"
        );
    }
    let r = ctl.handle_task_list(None, None);
    assert_eq!(r["ok"], true, "read-only list still works in PLAN: {}", r);

    // BUILD again: the same build task claim and verify step work.
    ctl.set_plan_block(false);
    let r = ctl.handle_task_claim(&tid, "a1");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_task_done(&plan, "planned");
    assert_eq!(r["ok"], true, "resp is {}", r);
    let r = ctl.handle_build_step();
    assert_eq!(r["ok"], true, "resp is {}", r);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn task_dispatch_routes_to_enabled_provider_and_keeps_freebuff_acked() {
    let _guard = lock_env();
    let home = format!("/tmp/bd_ctl_provider_dispatch_{}", std::process::id());
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
    let mut settings = config::load_settings();
    settings.freebuff_ack = false;
    settings.freebuff_automation_ack = false;
    settings.provider_slots = crate::providers::default_slots();
    settings.provider_slots[2].enabled = true; // OpenCode, Support
    settings.provider_slots[3].enabled = true; // Kilo, Heavy
    config::save_settings(&settings).unwrap();
    let ctl = Control::start();
    ctl.set_routes(test_routes());
    let r = ctl.handle_task_add_full(
        "Provider task",
        "do work",
        "proj",
        None,
        "normal",
        "",
        "",
        "",
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let tid = r["task"]["id"].as_str().unwrap().to_string();
    // Explicit a1 is refused while Freebuff automation is off.
    let r = ctl.handle_task_dispatch(Some("a1"));
    assert_eq!(r["ok"], false, "resp is {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("Freebuff automation is off"),
        "resp is {}",
        r
    );
    // Auto dispatch picks the Heavy Kilo slot and queues a worker job.
    let r = ctl.handle_task_dispatch(None);
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["account"], "kilo", "resp is {}", r);
    assert!(
        r["job"].as_str().is_some_and(|j| j.starts_with('w')),
        "resp is {}",
        r
    );
    let tasks = crate::autopilot::list(None, None);
    let t = tasks.iter().find(|t| t.id == tid).unwrap();
    assert_eq!(t.status, "claimed");
    assert_eq!(t.account, "kilo");
    let jobs = crate::worker_queue::pending();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].target, "kilo");
    assert!(
        jobs[0].text.contains("Provider task"),
        "job text: {}",
        jobs[0].text
    );
    // Kilo is busy; the support role target picks OpenCode.
    let r = ctl.handle_task_add_full(
        "Second task",
        "",
        "proj",
        None,
        "normal",
        "",
        "",
        "",
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], true, "resp is {}", r);
    let tid2 = r["task"]["id"].as_str().unwrap().to_string();
    let r = ctl.handle_task_dispatch(Some("support"));
    assert_eq!(r["ok"], true, "resp is {}", r);
    assert_eq!(r["account"], "opencode", "resp is {}", r);
    let jobs = crate::worker_queue::pending();
    assert!(
        jobs.iter()
            .any(|j| j.target == "opencode" && j.text.contains("Second task"))
    );
    // Both providers busy: the next auto dispatch is refused with a clear error.
    let r = ctl.handle_task_add_full(
        "Third task",
        "",
        "proj",
        None,
        "normal",
        "",
        "",
        "",
        "",
        "",
        "",
    );
    assert_eq!(r["ok"], true);
    let r = ctl.handle_task_dispatch(None);
    assert_eq!(r["ok"], false, "both providers busy: {}", r);
    assert!(
        r["error"]
            .as_str()
            .unwrap()
            .contains("no enabled non-Freebuff worker slot is idle"),
        "resp is {}",
        r
    );
    // Freebuff never received a claimed task.
    let tasks = crate::autopilot::list(None, None);
    assert!(tasks.iter().all(|t| t.account != "a1" && t.account != "a2"));
    let _ = crate::autopilot::finish(&tid, "done", true, crate::util::now_ms());
    let _ = crate::autopilot::finish(&tid2, "done", true, crate::util::now_ms());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn task_board_http_route_filters_projects_builds_and_old_history() {
    let _guard = lock_env();
    let home = std::env::temp_dir().join(format!("bd_ctl_task_board_http_{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let cfg = home.join("cfg");
    let builds = cfg.join("builds");
    fs::create_dir_all(&builds).unwrap();
    unsafe { std::env::set_var("BUFFDECK_HOME", &cfg) };
    let ctl = Control::start();
    let now = crate::util::now_ms();
    let alpha = crate::autopilot::add("alpha task", "", "Alpha", "", now - 5_000).unwrap();
    let beta = crate::autopilot::add("beta task", "", "beta", "", now - 4_000).unwrap();
    assert_ne!(alpha.id, beta.id);
    let old_stamp = (chrono::Utc::now() - chrono::Duration::days(3))
        .format("%Y-%m-%d %H:%M UTC")
        .to_string();
    let write_report = |id: &str, project: &str, status: &str| {
        let text = format!(
            "# Build: {}\n\n- **ID:** {}\n- **Status:** {}\n- **Project:** {}\n- **Updated:** {}\n",
            id, id, status, project, old_stamp
        );
        fs::write(builds.join(format!("{}.md", id)), text).unwrap();
    };
    write_report("old-alpha", "Alpha", "done");
    write_report("old-beta", "beta", "failed");

    // Project filter + history: only Alpha's task and Alpha's old report.
    let out = handle_task_board_http(&ctl, r#"{"pull":false,"project":"alpha","history":true}"#);
    assert_eq!(out["ok"], true, "{out}");
    assert_eq!(out["filter"]["project"], "alpha", "{out}");
    assert_eq!(out["filter"]["build"], "", "{out}");
    assert_eq!(out["counts"]["waiting"], 1, "{out}");
    let rows: Vec<&Value> = out["columns"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|v| v.as_array().unwrap().iter())
        .collect();
    assert_eq!(rows.len(), 1, "{out}");
    assert_eq!(rows[0]["project"], "Alpha", "{out}");
    assert_eq!(out["history_total"], 1, "{out}");
    assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");
    assert_eq!(out["history"][0]["project"], "Alpha", "{out}");

    // Combined project + build filter: the build must match the task build
    // id or the old report id; no beta leak.
    let out = handle_task_board_http(
        &ctl,
        r#"{"pull":false,"project":"Alpha","build":"old-alpha","history":true}"#,
    );
    assert_eq!(out["filter"]["project"], "Alpha", "{out}");
    assert_eq!(out["filter"]["build"], "old-alpha", "{out}");
    assert_eq!(out["counts"]["waiting"], 0, "{out}");
    assert_eq!(out["history_total"], 1, "{out}");
    assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");

    let out = handle_task_board_http(&ctl, r#"{"pull":false,"build":"old-beta","history":true}"#);
    assert_eq!(out["filter"]["build"], "old-beta", "{out}");
    assert_eq!(out["history_total"], 1, "{out}");
    assert_eq!(out["history"][0]["id"], "old-beta", "{out}");

    // History without a filter lists both old reports, newest first (tie
    // on timestamp sorts by id), and the unfiltered board has both tasks.
    let out = handle_task_board_http(&ctl, r#"{"pull":false,"history":true}"#);
    assert!(out.get("filter").is_none(), "{out}");
    assert_eq!(out["counts"]["waiting"], 2, "{out}");
    assert_eq!(out["history_total"], 2, "{out}");
    assert_eq!(out["history"][0]["id"], "old-alpha", "{out}");
    assert_eq!(out["history"][1]["id"], "old-beta", "{out}");

    // Default body keeps the old shape; wrong field types are ignored.
    let out = handle_task_board_http(&ctl, r#"{"pull":false}"#);
    assert!(out.get("filter").is_none(), "{out}");
    assert!(out.get("history").is_none(), "{out}");
    assert_eq!(out["counts"]["waiting"], 2, "{out}");
    let out = handle_task_board_http(
        &ctl,
        r#"{"pull":false,"project":5,"build":null,"history":"yes"}"#,
    );
    assert!(out.get("filter").is_none(), "{out}");
    assert!(out.get("history").is_none(), "{out}");
    // Malformed JSON falls back to the default board request.
    let out = handle_task_board_http(&ctl, "{bad");
    assert_eq!(out["ok"], true, "{out}");
    assert!(out.get("filter").is_none(), "{out}");
    let _ = fs::remove_dir_all(&home);
}
