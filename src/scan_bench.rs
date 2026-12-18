//! `buffdeck --scan-bench [N]`: synthetic benchmark for the history scan cache.
//!
//! Builds N chat folders under a temp directory, then times the cold scan, the
//! cached steady-state scan, a one-chat change scan, a live-tab lookup, and the
//! stats recompute that follows a full result (the worker does it, not the UI).

use crate::config::Profile;
use crate::scan::ChatCache;
use crate::stats;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

fn ms(t: &Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn chat_id(i: usize) -> String {
    format!(
        "2026-12-17T{:02}-{:02}-{:02}.{:03}Z",
        6 + (i / 3600) % 18,
        (i / 60) % 60,
        i % 60,
        i % 1000
    )
}

fn backdate(path: &Path, secs_ago: u64) {
    let when = SystemTime::now()
        .checked_sub(Duration::from_secs(secs_ago))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    if let Ok(f) = fs::File::options().write(true).open(path) {
        let _ = f.set_times(std::fs::FileTimes::new().set_modified(when));
    }
}

fn write_synthetic(cfg: &Path, i: usize, n: usize) -> PathBuf {
    let id = chat_id(i);
    let dir = cfg.join("projects").join("Work").join("chats").join(&id);
    fs::create_dir_all(&dir).unwrap();
    let is_newest = i + 1 == n;
    let pid: u32 = if is_newest {
        424242
    } else {
        1000 + (i as u32 % 900)
    };
    let turns = if i.is_multiple_of(7) { 8 } else { 2 };
    let mut msgs: Vec<String> = Vec::new();
    let mut log = String::new();
    for turn in 0..turns {
        let base = 1_790_000_000_000u64 + (i as u64) * 10_000 + (turn as u64) * 100;
        let prompt = format!("bench prompt {i}-{turn}");
        msgs.push(format!(
            r#"{{"variant":"user","id":"user-{base}","content":"{prompt}","timestamp":"2026-12-17T06:00:00.000Z"}}"#
        ));
        msgs.push(format!(
            r#"{{"variant":"ai","id":"ai-{start}-bench","isComplete":true,"credits":0.01,"completionTime":"1s","blocks":[{{"type":"text","textType":"reasoning","content":"thinking about {i}-{turn}"}},{{"type":"tool","toolName":"read_files","agentId":"main-agent"}},{{"type":"text","textType":"text","content":"bench answer {i}-{turn} with some text"}}]}}"#,
            start = base - 1
        ));
        log.push_str(&format!(
            "{{\"level\":\"INFO\",\"pid\":{pid},\"msg\":\"Start agent main (run-{i} - freebuff)\",\"timestamp\":\"2026-12-17T06:00:00.000Z\",\"data\":{{\"iteration\":{turn},\"contextTokenCount\":{ctx},\"prompt\":\"{prompt}\"}}}}\n{{\"level\":\"INFO\",\"pid\":{pid},\"msg\":\"End agent main (run-{i} - freebuff)\",\"timestamp\":\"2026-12-17T06:00:01.000Z\",\"data\":{{\"iteration\":{turn},\"agentId\":\"main-agent\",\"duration\":1000,\"stepCreditsUsed\":0.01,\"toolCalls\":[{{\"toolName\":\"read_files\"}},{{\"toolName\":\"edit_file\"}}]}}}}\n",
            ctx = 5000 + turn * 500
        ));
    }
    let messages = format!("[{}]", msgs.join(","));
    let title = format!("Bench chat {i}\n");
    fs::write(dir.join("chat-messages.json"), messages).unwrap();
    fs::write(dir.join("log.jsonl"), log).unwrap();
    fs::write(dir.join("chat-title.txt"), &title).unwrap();
    fs::write(dir.join("chat-meta.json"), "{}").unwrap();
    let mut run_state = format!(
        r#"{{"sessionState":{{"fileContext":{{"cwd":"/home/bench/proj-{i}","projectRoot":"/home/bench/proj-{i}"}}}}}}"#
    );
    if i.is_multiple_of(10) {
        // Large run-state files like the real CLI writes (hundreds of KB).
        let pad = "x".repeat(150_000);
        run_state = format!(
            r#"{{"sessionState":{{"fileContext":{{"cwd":"/home/bench/proj-{i}","projectRoot":"/home/bench/proj-{i}"}},"blob":"{pad}"}},"other":{{"k":"{pad}"}}}}"#
        );
    }
    fs::write(dir.join("run-state.json"), run_state).unwrap();
    if !is_newest {
        // Older chats: files modified an hour or more ago, like a real history.
        let ago = 3600 + (n - i) as u64;
        for name in [
            "chat-messages.json",
            "log.jsonl",
            "chat-title.txt",
            "chat-meta.json",
            "run-state.json",
        ] {
            backdate(&dir.join(name), ago);
        }
        backdate(&dir, ago);
    }
    dir
}

fn append_turn(dir: &Path, prompt: &str, ts: u64) {
    let path = dir.join("chat-messages.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|_| "[]".into());
    let base = text.trim_end().trim_end_matches(']').to_string();
    let extra = format!(
        r#",{{"variant":"user","id":"user-{ts}","content":"{prompt}"}},{{"variant":"ai","id":"ai-{start}-bench","isComplete":true,"blocks":[{{"type":"text","textType":"text","content":"answer to {prompt}"}}]}}]"#,
        start = ts - 1
    );
    fs::write(&path, format!("{base}{extra}")).unwrap();
}

pub fn run(n: usize) -> i32 {
    let n = n.max(1);
    let base: PathBuf =
        std::env::temp_dir().join(format!("buffdeck-scan-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let cfg = base.join("freebuff");
    let profiles = vec![Profile {
        slot: 0,
        name: "Bench".into(),
        email: None,
        logged_in: false,
        held: false,
        config_dir: cfg.clone(),
    }];

    let t = Instant::now();
    for i in 0..n {
        write_synthetic(&cfg, i, n);
    }
    let create_ms = ms(&t);

    let mut cache = ChatCache::new();
    let t = Instant::now();
    let cold = cache.scan_arc(&profiles);
    let cold_ms = ms(&t);
    if cold.len() != n {
        eprintln!("scan-bench: expected {n} chats, got {}", cold.len());
        let _ = fs::remove_dir_all(&base);
        return 1;
    }
    let cold_parses = cache.parses;

    let t = Instant::now();
    let warm = cache.scan_arc(&profiles);
    let warm_ms = ms(&t);
    let warm_parses = cache.parses - cold_parses;
    let warm_same = std::sync::Arc::ptr_eq(&cold, &warm);

    // Change one old chat: append a turn.
    let oldest_dir = cfg
        .join("projects")
        .join("Work")
        .join("chats")
        .join(chat_id(0));
    append_turn(&oldest_dir, "changed prompt", 3000);
    let t = Instant::now();
    let after_change = cache.scan_arc(&profiles);
    let change_ms = ms(&t);
    let change_parses = cache.parses - cold_parses - warm_parses;

    // Live refresh: the newest chat gets a new answer, then a worker-style lookup
    // searches recent chats for its process id.
    let newest_dir = cfg
        .join("projects")
        .join("Work")
        .join("chats")
        .join(chat_id(n - 1));
    append_turn(&newest_dir, "live prompt", 4000);
    let live_floor = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
        - 60_000;
    let t = Instant::now();
    let live = cache.live_chat(&profiles[0], Some(424242), live_floor);
    let live_ms = ms(&t);
    let live_ok = live.as_ref().map(|c| c.last_prompt.as_str()) == Some("live prompt");

    // Stats recompute that follows a full scan (runs on the worker thread).
    let t = Instant::now();
    let updated_stats = stats::compute_stats(&after_change, 14);
    let stats_ms = ms(&t);

    println!("buffdeck scan-bench: {n} synthetic chats (fixture created in {create_ms:.1} ms)");
    println!("  cold full scan      : {cold_ms:8.2} ms  ({cold_parses} chats parsed)");
    println!(
        "  warm full scan      : {warm_ms:8.2} ms  ({warm_parses} chats parsed, same snapshot: {warm_same})"
    );
    println!("  one-chat change scan: {change_ms:8.2} ms  ({change_parses} chats parsed)");
    println!("  live chat refresh   : {live_ms:8.2} ms  (found updated chat: {live_ok})");
    println!(
        "  stats recompute     : {stats_ms:8.2} ms  ({} chats, {} projects)",
        updated_stats.chats, updated_stats.projects
    );
    let ratio = if warm_ms > 0.0 {
        cold_ms / warm_ms
    } else {
        f64::INFINITY
    };
    println!("  steady-state speedup: {ratio:.1}x");

    let _ = fs::remove_dir_all(&base);
    if warm_parses != 0 || change_parses != 1 || !live_ok || !warm_same {
        eprintln!("scan-bench: unexpected parse counts or missing live chat");
        return 1;
    }
    if ratio < 5.0 {
        eprintln!("scan-bench: steady-state scan is less than 5x faster than the cold scan");
        return 1;
    }
    0
}
