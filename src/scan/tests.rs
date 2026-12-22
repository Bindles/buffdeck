use super::*;
use crate::config::Profile;
use crate::history::{self, HiddenChat};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

fn profile_at(cfg: PathBuf) -> Profile {
    Profile {
        slot: 0,
        name: "Test".into(),
        email: None,
        logged_in: true,
        held: false,
        config_dir: cfg,
    }
}

/// Restores process env vars when dropped. Hold `TEST_ENV_LOCK` around it.
struct EnvRestore(Vec<(&'static str, Option<std::ffi::OsString>)>);

impl EnvRestore {
    fn apply(pairs: &[(&'static str, PathBuf)]) -> Self {
        let mut saved = Vec::with_capacity(pairs.len());
        for (key, value) in pairs {
            saved.push((*key, std::env::var_os(key)));
            unsafe { std::env::set_var(key, value) };
        }
        Self(saved)
    }
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        for (key, old) in self.0.drain(..) {
            match old {
                Some(v) => unsafe { std::env::set_var(key, v) },
                None => unsafe { std::env::remove_var(key) },
            }
        }
    }
}

/// Point the scan engine's home and desktop-home at temp folders so it
/// never reads the user's real Freebuff config or desktop database.
fn isolate_scan_env(base: &Path) -> EnvRestore {
    let home = base.join("buffdeck_home");
    let desktop = base.join("desktop_home");
    let _ = fs::create_dir_all(&home);
    let _ = fs::create_dir_all(&desktop);
    EnvRestore::apply(&[("BUFFDECK_HOME", home), ("BUFFDECK_DESKTOP_HOME", desktop)])
}

fn write_chat(cfg: &Path, name: &str, prompt: &str) -> PathBuf {
    let dir = cfg.join("projects").join("Work").join("chats").join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("chat-messages.json"),
        format!(
            r#"[{{"variant":"user","id":"user-1000","content":"{prompt}"}},{{"variant":"ai","id":"ai-999-x","isComplete":true,"credits":0.5,"completionTime":"1s","blocks":[{{"type":"text","textType":"reasoning","content":"think"}},{{"type":"tool","toolName":"read_files","agentId":"main-agent"}},{{"type":"text","textType":"text","content":"answer to {prompt}"}}]}}]"#
        ),
    )
    .unwrap();
    fs::write(
        dir.join("log.jsonl"),
        format!(
            "{{\"level\":\"INFO\",\"pid\":123,\"msg\":\"Start agent main (run-1 - freebuff)\",\"timestamp\":\"2026-12-17T06:00:00.000Z\",\"data\":{{\"iteration\":1,\"contextTokenCount\":5000,\"prompt\":\"{prompt}\"}}}}\n{{\"level\":\"INFO\",\"pid\":123,\"msg\":\"End agent main (run-1 - freebuff)\",\"timestamp\":\"2026-12-17T06:00:01.000Z\",\"data\":{{\"iteration\":1,\"agentId\":\"main-agent\",\"duration\":1000,\"stepCreditsUsed\":0.25,\"toolCalls\":[{{\"toolName\":\"read_files\"}}]}}}}\n"
        ),
    )
    .unwrap();
    fs::write(dir.join("chat-title.txt"), format!("Title {prompt}\n")).unwrap();
    fs::write(dir.join("chat-meta.json"), "{}").unwrap();
    dir
}

#[test]
fn cache_skips_unchanged_and_reparses_changed() {
    let base = std::env::temp_dir().join(format!("bd_scan_cache_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let cfg = base.join("freebuff");
    write_chat(&cfg, "2026-12-17T06-01-00.000Z", "one");
    write_chat(&cfg, "2026-12-17T06-02-00.000Z", "two");
    let d3 = write_chat(&cfg, "2026-12-17T06-03-00.000Z", "three");
    let profiles = vec![profile_at(cfg.clone())];
    let mut cache = ChatCache::new();
    let a = cache.scan_arc(&profiles);
    assert_eq!(a.len(), 3);
    assert_eq!(cache.parses, 3);
    assert!(
        a.iter().all(|c| c.transcript.is_empty()),
        "the full-list snapshot keeps no chat transcripts"
    );
    assert_eq!(a[0].last_prompt, "three");
    assert_eq!(a[0].project_root, "Work");
    assert_eq!(
        a[0].turn_answers,
        vec![("three".to_string(), "answer to three".to_string())]
    );
    assert_eq!(a[0].tool_calls, 1);
    assert_eq!(a[0].credits, 0.75);
    let b = cache.scan_arc(&profiles);
    assert_eq!(cache.parses, 3, "unchanged chats must not be parsed again");
    assert!(Arc::ptr_eq(&a, &b), "unchanged scan reuses the snapshot");
    assert_eq!(cache.revision, 1);
    // Change one chat: only that chat is parsed again.
    fs::write(d3.join("chat-title.txt"), "Renamed\n").unwrap();
    let c = cache.scan_arc(&profiles);
    assert_eq!(cache.parses, 4);
    assert_eq!(c[0].title, "Renamed");
    assert_eq!(cache.revision, 2);
    // Delete one chat and add another.
    fs::remove_dir_all(&d3).unwrap();
    write_chat(&cfg, "2026-12-17T06-04-00.000Z", "four");
    let d = cache.scan_arc(&profiles);
    assert_eq!(d.len(), 3);
    assert_eq!(cache.parses, 5);
    assert!(d.iter().any(|c| c.last_prompt == "four"));
    assert!(!d.iter().any(|c| c.chat_id == "2026-12-17T06-03-00.000Z"));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn cached_history_scan_reuses_and_refreshes_snapshot() {
    let base = std::env::temp_dir().join(format!(
        "bd_scan_history_cached_{}_{}",
        std::process::id(),
        crate::util::now_ms()
    ));
    let _ = fs::remove_dir_all(&base);
    let cfg = base.join("freebuff");
    write_chat(&cfg, "2026-12-17T06-11-00.000Z", "first prompt");
    let profiles = vec![profile_at(cfg.clone())];
    let a = scan_history_cached(&profiles);
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].last_prompt, "first prompt");
    let b = scan_history_cached(&profiles);
    assert!(
        Arc::ptr_eq(&a, &b),
        "unchanged chats reuse the cached snapshot"
    );
    // A changed chat file gives a fresh snapshot.
    let dir = cfg.join("projects/Work/chats/2026-12-17T06-11-00.000Z");
    fs::write(dir.join("chat-title.txt"), "A much longer new title\n").unwrap();
    let c = scan_history_cached(&profiles);
    assert!(!Arc::ptr_eq(&a, &c));
    assert_eq!(c[0].title, "A much longer new title");
    assert_eq!(c[0].last_prompt, "first prompt");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn live_chat_reuses_cache_and_picks_changed() {
    let base = std::env::temp_dir().join(format!("bd_scan_live_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let cfg = base.join("freebuff");
    let d1 = write_chat(&cfg, "2026-12-17T06-01-00.000Z", "old");
    let d2 = write_chat(&cfg, "2026-12-17T06-02-00.000Z", "newer");
    let log = fs::read_to_string(d1.join("log.jsonl"))
        .unwrap()
        .replace("\"pid\":123", "\"pid\":999");
    fs::write(d1.join("log.jsonl"), log).unwrap();
    let profiles = vec![profile_at(cfg.clone())];
    let mut cache = ChatCache::new();
    let a = cache.scan_arc(&profiles);
    assert_eq!(a.len(), 2);
    let parses = cache.parses;
    let c = cache
        .live_chat(&profiles[0], Some(123), 0)
        .expect("live chat");
    assert_eq!(c.last_prompt, "newer");
    assert!(
        !c.transcript.is_empty(),
        "the live summary carries the CHAT transcript"
    );
    assert_eq!(
        cache.parses,
        parses + 1,
        "first live lookup adds the transcript once"
    );
    let parses_live = cache.parses;
    let c = cache
        .live_chat(&profiles[0], Some(123), 0)
        .expect("live chat again");
    assert_eq!(c.last_prompt, "newer");
    assert_eq!(cache.parses, parses_live, "live summary is reused");
    let c = cache
        .live_chat(&profiles[0], Some(999), 0)
        .expect("old chat");
    assert_eq!(c.last_prompt, "old");
    assert_eq!(cache.parses, parses_live + 1);
    assert!(cache.live_chat(&profiles[0], Some(4242), 0).is_none());
    assert!(cache.live_chat(&profiles[0], Some(123), i64::MAX).is_none());
    // A change to the newest chat is picked up by the next live lookup.
    let msgs = fs::read_to_string(d2.join("chat-messages.json")).unwrap();
    let more = msgs.trim_end().trim_end_matches(']').to_string()
        + r#",{"variant":"user","id":"user-2000","content":"newest"},{"variant":"ai","id":"ai-1999-x","isComplete":true,"blocks":[{"type":"text","textType":"text","content":"latest answer"}]}]"#;
    fs::write(d2.join("chat-messages.json"), more).unwrap();
    let c = cache
        .live_chat(&profiles[0], Some(123), 0)
        .expect("updated chat");
    assert_eq!(c.last_prompt, "newest");
    assert_eq!(c.last_ai, "latest answer");
    assert!(c.last_ai_done);
    assert_eq!(cache.parses, parses_live + 2);
    // The next full scan rebuilds the snapshot from the updated cache.
    let b = cache.scan_arc(&profiles);
    assert_eq!(b[0].last_prompt, "newest");
    assert!(
        b[0].transcript.is_empty(),
        "the rebuilt snapshot drops the transcript again"
    );
    assert_eq!(cache.revision, 2);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn large_run_state_and_odd_shapes_parse() {
    let base = std::env::temp_dir().join(format!("bd_scan_rs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir = base
        .join("projects")
        .join("Work")
        .join("chats")
        .join("2026-12-17T06-01-00.000Z");
    fs::create_dir_all(&dir).unwrap();
    let pad = "x".repeat(200_000);
    let rs = format!(
        r#"{{"sessionState":{{"fileContext":{{"cwd":"/home/me/proj","projectRoot":"/home/me/proj"}},"big":"{pad}","nested":{{"a":[1,2,3],"b":"{pad}"}}}},"other":{{"k":"v"}}}}"#
    );
    fs::write(dir.join("run-state.json"), rs).unwrap();
    fs::write(dir.join("chat-title.txt"), "T\n").unwrap();
    let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
    assert_eq!(chat.project_root, "/home/me/proj");
    // A wrong-typed cwd falls back to projectRoot, like the value reader did.
    fs::write(
        dir.join("run-state.json"),
        r#"{"sessionState":{"fileContext":{"cwd":5,"projectRoot":"/fallback/root"}}}"#,
    )
    .unwrap();
    let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
    assert_eq!(chat.project_root, "/fallback/root");
    // Odd block shapes still parse through the value fallback.
    fs::write(
        dir.join("chat-messages.json"),
        r#"[{"variant":"user","content":"q"},{"variant":"ai","isComplete":true,"content":"fallback answer","blocks":"not-an-array"}]"#,
    )
    .unwrap();
    let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
    assert_eq!(chat.last_ai, "fallback answer");
    assert!(chat.last_ai_done);
    assert_eq!(
        chat.turn_answers,
        vec![("q".to_string(), "fallback answer".to_string())]
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn engine_answers_live_requests() {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("bd_scan_eng_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let _env = isolate_scan_env(&base);
    let cfg = base.join("freebuff");
    write_chat(&cfg, "2026-12-17T06-01-00.000Z", "hello");
    let profiles = vec![profile_at(cfg.clone())];
    let engine = ScanEngine::start();
    engine.request(ScanRequest {
        profiles: profiles.clone(),
        full: false,
        live: vec![LiveQuery {
            slot: 0,
            pid: Some(123),
            since_ms: 0,
            started_at: 77,
            ticket: 9,
        }],
        hidden: Vec::new(),
    });
    let mut got = None;
    for _ in 0..400 {
        if let Some(out) = engine.poll() {
            got = Some(out);
            break;
        }
        thread::sleep(std::time::Duration::from_millis(5));
    }
    let out = got.expect("engine result");
    assert_eq!(out.live_done[0], (9, 77));
    assert_eq!(
        out.live_chats[0].as_ref().map(|c| c.last_prompt.as_str()),
        Some("hello")
    );
    assert_eq!(out.live_done[1].0, 0);
    drop(engine);
    let _ = fs::remove_dir_all(&base);
}

fn wait_out(engine: &ScanEngine) -> Arc<ScanOutput> {
    for _ in 0..600 {
        if let Some(out) = engine.poll() {
            return out;
        }
        thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("engine result");
}

#[test]
fn engine_hides_incognito_chat_and_restores_it_when_cleared() {
    let _guard = crate::util::TEST_ENV_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let base = std::env::temp_dir().join(format!("bd_scan_hidden_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let _env = isolate_scan_env(&base);
    let cfg = base.join("freebuff");
    // write_chat logs pid 123 for the first chat; give the second pid 999.
    write_chat(&cfg, "2026-12-17T06-01-00.000Z", "secret");
    let d2 = write_chat(&cfg, "2026-12-17T06-02-00.000Z", "visible");
    let log = fs::read_to_string(d2.join("log.jsonl"))
        .unwrap()
        .replace("\"pid\":123", "\"pid\":999");
    fs::write(d2.join("log.jsonl"), log).unwrap();
    let profiles = vec![profile_at(cfg.clone())];
    let engine = ScanEngine::start();
    let hidden = vec![HiddenChat {
        tab: 0,
        slot: 0,
        pid: Some(123),
        since_ms: 0,
    }];
    engine.request(ScanRequest {
        profiles: profiles.clone(),
        full: true,
        live: vec![LiveQuery {
            slot: 0,
            pid: Some(123),
            since_ms: 0,
            started_at: 55,
            ticket: 3,
        }],
        hidden: hidden.clone(),
    });
    let out = wait_out(&engine);
    assert_eq!(out.chats.len(), 1);
    assert_eq!(out.chats[0].last_prompt, "visible");
    assert_eq!(out.stats.chats, 1, "stats must exclude the incognito chat");
    // The live lookup for the incognito tab must not return its chat.
    assert!(out.live_chats[0].is_none());
    assert_eq!(out.live_done[0], (3, 55));
    let rev = out.chats_rev;
    // Hidden cleared (tab closed): the chat is listed again and stats refresh.
    engine.request(ScanRequest {
        profiles: profiles.clone(),
        full: false,
        live: Vec::new(),
        hidden: Vec::new(),
    });
    let out = wait_out(&engine);
    assert_eq!(out.chats.len(), 2);
    assert_eq!(
        out.stats.chats, 2,
        "stats rebuild when the incognito chat returns"
    );
    assert_eq!(out.chats_rev, rev + 1);
    drop(engine);
    let _ = fs::remove_dir_all(&base);
}
