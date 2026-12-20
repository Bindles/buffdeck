//! Unit tests for the HISTORY filters, pins, and FIND CURRENT CHAT ordering.

use super::{
    ChatSummary, current_chat_hint, current_first, filter_chat_hits, filter_chats, history_meta,
    pinned_chats_with, start_of_today_ms,
};
use crate::util::now_ms;
use std::path::PathBuf;

fn chat(
    key: &str,
    slot: usize,
    updated_at: i64,
    tools: u32,
    prompts: Vec<&str>,
    answers: Vec<(&str, &str)>,
) -> ChatSummary {
    ChatSummary {
        slot,
        project: "proj".into(),
        project_root: "/work/proj".into(),
        chat_id: key.into(),
        dir: PathBuf::from(format!("/chats/{}", key)),
        title: format!("title {}", key),
        first_prompt: prompts.first().copied().unwrap_or("").into(),
        last_prompt: prompts.last().copied().unwrap_or("").into(),
        prompts: prompts.into_iter().map(str::to_string).collect(),
        last_ai: answers
            .last()
            .map(|(_, a)| a.to_string())
            .unwrap_or_default(),
        turn_answers: answers
            .into_iter()
            .map(|(p, a)| (p.to_string(), a.to_string()))
            .collect(),
        prompt_times: Vec::new(),
        last_ai_done: true,
        created_at: updated_at - 1000,
        updated_at,
        messages: 2,
        user_messages: 1,
        ai_messages: 1,
        tool_calls: tools,
        tools: Vec::new(),
        context_tokens: 0,
        prompt_tokens: 0,
        credits: 0.0,
        duration_ms: 0,
        steps: Vec::new(),
        agents: Vec::new(),
        context_series: Vec::new(),
        unclosed_steps: 0,
        active_tool: None,
        transcript: Vec::new(),
        desktop: None,
    }
}

#[test]
fn filter_finds_word_only_in_an_answer() {
    let chats = vec![
        chat(
            "a",
            0,
            3000,
            2,
            vec!["write the docs"],
            vec![("write the docs", "the widget uses a cache")],
        ),
        chat("b", 1, 2000, 0, vec!["plain question"], vec![]),
    ];
    let meta = history_meta::HistoryMeta::default();
    let hits = filter_chats(&chats, "widget", false, None, i64::MIN, &meta);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].chat_id, "a");
    assert_eq!(
        crate::history::answer_match(&hits[0], "widget").as_deref(),
        Some("the widget uses a cache")
    );
    // Prompt text and answer text both match.
    let both = filter_chats(&chats, "plain", false, None, i64::MIN, &meta);
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].chat_id, "b");
}

#[test]
fn filter_keeps_answer_snippet_when_field_also_matches() {
    let chats = vec![chat(
        "both",
        0,
        1000,
        0,
        vec!["deploy checklist"],
        vec![("deploy checklist", "the deploy finished cleanly")],
    )];
    let meta = history_meta::HistoryMeta::default();
    let hits = filter_chat_hits(&chats, "deploy", false, None, i64::MIN, &meta);
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].answer_hit.as_deref(),
        Some("the deploy finished cleanly")
    );
}

#[test]
fn filter_matches_unicode_fields_and_answers() {
    let chats = vec![chat(
        "u",
        0,
        1000,
        0,
        vec!["Caf\u{e9} menu"],
        vec![("question", "the \u{dc}BERZEUGUNG works")],
    )];
    let meta = history_meta::HistoryMeta::default();
    let field = filter_chats(&chats, "CAF\u{c9}", false, None, i64::MIN, &meta);
    assert_eq!(field.len(), 1);
    let answer = filter_chats(&chats, "\u{fc}ber", false, None, i64::MIN, &meta);
    assert_eq!(answer.len(), 1);
    assert_eq!(answer[0].chat_id, "u");
    assert_eq!(
        crate::history::answer_match(&answer[0], "\u{fc}ber").as_deref(),
        Some("the \u{dc}BERZEUGUNG works")
    );
    assert!(filter_chats(&chats, "missing", false, None, i64::MIN, &meta).is_empty());
}

#[test]
fn filter_applies_account_tools_and_date() {
    let chats = vec![
        chat("a", 0, 10_000, 2, vec!["one"], vec![]),
        chat("b", 1, 20_000, 0, vec!["two"], vec![]),
        chat("c", 1, 30_000, 3, vec!["three"], vec![]),
    ];
    let meta = history_meta::HistoryMeta::default();
    let slot1 = filter_chats(&chats, "", false, Some(1), i64::MIN, &meta);
    assert_eq!(slot1.len(), 2);
    assert!(slot1.iter().all(|c| c.slot == 1));
    let with_tools = filter_chats(&chats, "", true, None, i64::MIN, &meta);
    assert_eq!(with_tools.len(), 2);
    assert!(with_tools.iter().all(|c| c.tool_calls > 0));
    let recent = filter_chats(&chats, "", false, None, 25_000, &meta);
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].chat_id, "c");
}

#[test]
fn pinned_chats_sort_first_then_newest() {
    let chats = vec![
        chat("old", 0, 10_000, 1, vec!["q"], vec![]),
        chat("new", 0, 30_000, 1, vec!["q"], vec![]),
        chat("mid", 0, 20_000, 1, vec!["q"], vec![]),
    ];
    let mut meta = history_meta::HistoryMeta::default();
    meta.toggle_pin(&chats[0].key());
    meta.set_note(&chats[2].key(), "remember this");
    let ordered = filter_chats(&chats, "", false, None, i64::MIN, &meta);
    let ids: Vec<&str> = ordered.iter().map(|c| c.chat_id.as_str()).collect();
    assert_eq!(ids, vec!["old", "new", "mid"]);
    let pinned = pinned_chats_with(&ordered, &meta);
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].chat_id, "old");
    assert_eq!(meta.note(&chats[2].key()), "remember this");
}

#[test]
fn current_first_moves_open_chats_to_front_and_keeps_order() {
    let chats = vec![
        chat("a", 0, 30_000, 0, vec!["q"], vec![]),
        chat("b", 0, 20_000, 0, vec!["q"], vec![]),
        chat("c", 0, 10_000, 0, vec!["q"], vec![]),
    ];
    let keys = vec![chats[2].key(), chats[0].key()];
    let ordered = current_first(chats.clone(), &keys);
    let ids: Vec<&str> = ordered.iter().map(|c| c.chat_id.as_str()).collect();
    assert_eq!(ids, vec!["a", "c", "b"]);
    // No open keys: order is unchanged.
    let same = current_first(chats, &[]);
    let ids: Vec<&str> = same.iter().map(|c| c.chat_id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b", "c"]);
}

#[test]
fn current_chat_hint_covers_missing_and_unindexed_chats() {
    let chats = vec![chat("a", 0, 1, 0, vec!["q"], vec![])];
    let key_a = chats[0].key();
    // No open chat: no hint.
    assert!(current_chat_hint(None, &chats).is_none());
    // Open chat is indexed: no hint.
    assert!(current_chat_hint(Some(&key_a), &chats).is_none());
    // Open chat is not indexed yet: amber hint.
    let hint = current_chat_hint(Some("/chats/new"), &chats).unwrap();
    assert!(hint.contains("NOT INDEXED YET"), "{}", hint);
    // No indexed chats at all: scanning hint.
    let hint = current_chat_hint(Some("/chats/new"), &[]).unwrap();
    assert!(hint.contains("SCANNING"), "{}", hint);
}

#[test]
fn today_cutoff_is_inside_the_current_day() {
    let start = start_of_today_ms();
    let now = now_ms();
    assert!(start <= now);
    assert!(now - start < 86_400_000 + 3_600_000);
}

/// Benchmark for the HISTORY search/list path: 1200 chats with 4 turns of
/// 12-line answers, half of which contain the query only in an answer.
/// Run with: cargo test bench_history_render_search -- --ignored --nocapture
#[test]
#[ignore]
fn bench_history_render_search() {
    use std::time::Instant;
    let mut chats: Vec<ChatSummary> = Vec::new();
    for i in 0..1200 {
        let mut answers: Vec<(String, String)> = Vec::new();
        for t in 0..4 {
            let mut answer = String::new();
            for line in 0..12 {
                if line == 5 && i % 2 == 0 && t == 1 {
                    answer.push_str("the Widget uses a warm cache for fast renders\n");
                } else {
                    answer.push_str("ordinary progress line about the project files and tests\n");
                }
            }
            answers.push((format!("prompt {i}-{t}"), answer));
        }
        let refs: Vec<(&str, &str)> = answers
            .iter()
            .map(|(p, a)| (p.as_str(), a.as_str()))
            .collect();
        chats.push(chat(
            &format!("chat-{i}"),
            i % 4,
            1_000_000 + i as i64,
            (i % 3) as u32,
            vec!["build the feature", "run the tests"],
            refs,
        ));
    }
    let mut meta = history_meta::HistoryMeta::default();
    for i in (0..1200).step_by(24) {
        meta.toggle_pin(&chats[i].key());
    }
    let q = "widget";
    let iterations = 20;
    // Render path: indices + one answer scan per chat; no chat clones.
    let start = Instant::now();
    let mut total = 0usize;
    for _ in 0..iterations {
        let rows = filter_chat_hits(&chats, q, false, None, i64::MIN, &meta);
        total += rows.len() + rows.iter().filter(|r| r.answer_hit.is_some()).count();
    }
    let search_ms = start.elapsed().as_secs_f64() * 1000.0 / iterations as f64;
    // Empty query (list open, no search): filter and sort, no answers.
    let start = Instant::now();
    for _ in 0..iterations {
        let rows = filter_chat_hits(&chats, "", false, None, i64::MIN, &meta);
        total += rows.len();
    }
    let list_ms = start.elapsed().as_secs_f64() * 1000.0 / iterations as f64;
    println!("history render search (1200 chats, query hits in answers): {search_ms:.3} ms/render");
    println!("history render list   (1200 chats, empty query + pins): {list_ms:.3} ms/render");
    assert_eq!(
        filter_chat_hits(&chats, q, false, None, i64::MIN, &meta).len(),
        600
    );
    assert!(total > 0);
}
