//! Per-directory usage rows for ONE (ONE-SPEC §5.7, §5.8).
//!
//! Rows live under `<root>/.buffdeck/usage.jsonl`. They carry only the
//! estimate fields: timestamp, directory root, chat, model, engine, prompt
//! tokens and tool calls. Unknown fields (for example a secret added by a bad
//! writer) are dropped on read and never written back.
#![allow(dead_code)]

use crate::folder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Label kept on every per-directory total: token counts are estimates.
pub const ESTIMATE_LABEL: &str = "estimated";

/// One usage row in `<root>/.buffdeck/usage.jsonl`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRow {
    #[serde(default)]
    pub ts: u64,
    #[serde(default)]
    pub dir_root: String,
    #[serde(default)]
    pub chat: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub tool_calls: u64,
}

/// Merged usage for one directory root across rows (and peer rows).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DirUsage {
    pub dir_root: String,
    pub prompt_tokens: u64,
    pub tool_calls: u64,
    pub chats: usize,
    pub rows: usize,
    pub estimate_label: String,
}

/// Path of the usage file in a project folder.
pub fn usage_path(root: &Path) -> PathBuf {
    root.join(".buffdeck").join("usage.jsonl")
}

/// Append one row under `<root>/.buffdeck/usage.jsonl`. The canonical root is
/// written into `dir_root`, and `.buffdeck/` is created when missing.
pub fn append_usage_row(root: &Path, row: &UsageRow) -> Result<UsageRow, String> {
    let dir = folder::directory_of(root)?;
    let mut stored = row.clone();
    stored.dir_root = dir.root.to_string_lossy().to_string();
    let path = usage_path(&dir.root);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let line =
        serde_json::to_string(&stored).map_err(|e| format!("cannot encode usage row: {}", e))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("cannot open {}: {}", path.display(), e))?;
    writeln!(file, "{}", line).map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    Ok(stored)
}

/// Read usage rows and count skipped bad lines. A missing file is empty, not
/// an error. Blank lines are ignored; corrupt or non-object lines are skipped.
pub fn read_usage_rows_report(root: &Path) -> (Vec<UsageRow>, usize) {
    let path = usage_path(root);
    let Ok(text) = fs::read_to_string(&path) else {
        return (Vec::new(), 0);
    };
    let mut rows = Vec::new();
    let mut skipped = 0usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<UsageRow>(line) {
            Ok(row) => rows.push(row),
            Err(_) => skipped += 1,
        }
    }
    (rows, skipped)
}

/// Read usage rows, skipping bad lines without an error.
pub fn read_usage_rows(root: &Path) -> Vec<UsageRow> {
    read_usage_rows_report(root).0
}

/// Concatenate local and peer usage rows for one merged total pass.
pub fn merge_usage_rows(local: &[UsageRow], peer: &[UsageRow]) -> Vec<UsageRow> {
    local.iter().chain(peer.iter()).cloned().collect()
}

/// Sum usage rows per canonical directory root (`folder::root_key`). Chats are
/// counted as unique chat names; desktop rows count as chats with 0 local
/// tokens. Every total keeps the estimate label.
pub fn totals_by_directory(rows: &[UsageRow]) -> BTreeMap<String, DirUsage> {
    struct Acc {
        dir_root: String,
        prompt_tokens: u64,
        tool_calls: u64,
        rows: usize,
        chats: BTreeSet<String>,
    }
    let mut accs: BTreeMap<String, Acc> = BTreeMap::new();
    for row in rows {
        let key = folder::root_key(&row.dir_root);
        let acc = accs.entry(key).or_insert_with(|| Acc {
            dir_root: row.dir_root.trim().to_string(),
            prompt_tokens: 0,
            tool_calls: 0,
            rows: 0,
            chats: BTreeSet::new(),
        });
        acc.prompt_tokens = acc.prompt_tokens.saturating_add(row.prompt_tokens);
        acc.tool_calls = acc.tool_calls.saturating_add(row.tool_calls);
        acc.rows += 1;
        let chat = row.chat.trim();
        if !chat.is_empty() {
            acc.chats.insert(chat.to_string());
        }
    }
    accs.into_iter()
        .map(|(key, a)| {
            (
                key,
                DirUsage {
                    dir_root: a.dir_root,
                    prompt_tokens: a.prompt_tokens,
                    tool_calls: a.tool_calls,
                    chats: a.chats.len(),
                    rows: a.rows,
                    estimate_label: ESTIMATE_LABEL.to_string(),
                },
            )
        })
        .collect()
}

/// The one estimate label shown next to token totals.
pub fn estimate_label() -> &'static str {
    ESTIMATE_LABEL
}

/// Compact per-directory usage line for TEAM and the hot list.
pub fn usage_line(t: &DirUsage) -> String {
    format!(
        "~{} tokens ({}), {} tool calls, {} chats",
        t.prompt_tokens, t.estimate_label, t.tool_calls, t.chats
    )
}

#[cfg(test)]
mod tests {
    use crate::usage::{
        ESTIMATE_LABEL, UsageRow, append_usage_row, estimate_label, merge_usage_rows,
        read_usage_rows_report, totals_by_directory, usage_line, usage_path,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-usage-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn row(dir_root: &str, chat: &str, tokens: u64, tools: u64) -> UsageRow {
        UsageRow {
            ts: 1_700_000_000_000,
            dir_root: dir_root.to_string(),
            chat: chat.to_string(),
            model: "Beam 1.0".into(),
            engine: "freebuff".into(),
            prompt_tokens: tokens,
            tool_calls: tools,
        }
    }

    #[test]
    fn fixture_rows_append_and_sum_by_directory() {
        let base = temp_dir("totals");
        let root = base.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let root_text = root.to_string_lossy().to_string();
        let r1 = row(&root_text, "c1", 100, 2);
        let r2 = row(&root_text, "c2", 50, 0);
        let r3 = row(&root_text, "desktop", 0, 1);
        append_usage_row(&root, &r1).unwrap();
        append_usage_row(&root, &r2).unwrap();
        append_usage_row(&root, &r3).unwrap();
        assert!(usage_path(&root).is_file());
        let rows = read_usage_rows_report(&root).0;
        assert_eq!(rows.len(), 3);
        let stored_root = crate::folder::directory_of(&root)
            .unwrap()
            .root
            .to_string_lossy()
            .to_string();
        assert_eq!(rows[0].dir_root, stored_root);
        let totals = totals_by_directory(&rows);
        assert_eq!(totals.len(), 1);
        let t = totals.values().next().unwrap();
        assert_eq!(t.prompt_tokens, 150);
        assert_eq!(t.tool_calls, 3);
        assert_eq!(t.chats, 3);
        assert_eq!(t.rows, 3);
        assert_eq!(t.estimate_label, ESTIMATE_LABEL);
        assert_eq!(estimate_label(), "estimated");
        let line = usage_line(t);
        assert!(line.contains("~150 tokens (estimated)"), "{line}");
        assert!(line.contains("3 chats"), "{line}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn missing_and_corrupt_rows_are_handled() {
        let base = temp_dir("corrupt");
        let root = base.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let (rows, skipped) = read_usage_rows_report(&root);
        assert!(rows.is_empty());
        assert_eq!(skipped, 0);
        let path = usage_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let root_text = root.to_string_lossy().to_string();
        let good = serde_json::to_string(&row(&root_text, "c1", 10, 1)).unwrap();
        let text =
            format!("{good}\n\n{{not json}}\n[1,2,3]\n{{\"chat\":\"c2\",\"prompt_tokens\":5}}\n");
        std::fs::write(&path, text).unwrap();
        let (rows, skipped) = read_usage_rows_report(&root);
        assert_eq!(rows.len(), 2, "blank lines are not rows; valid lines parse");
        assert_eq!(
            skipped, 2,
            "bad JSON object and non-object lines are skipped"
        );
        assert_eq!(rows[1].prompt_tokens, 5);
        // Appending after corrupt rows still adds a readable line.
        append_usage_row(&root, &row(&root_text, "c3", 7, 0)).unwrap();
        let (rows, skipped) = read_usage_rows_report(&root);
        assert_eq!(rows.len(), 3);
        assert_eq!(skipped, 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn extra_secret_fields_are_never_kept() {
        let base = temp_dir("secrets");
        let root = base.join("app");
        std::fs::create_dir_all(&root).unwrap();
        let path = usage_path(&root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = "{\"ts\":1,\"dir_root\":\"/tmp/app\",\"chat\":\"c1\",\"model\":\"Beam 1.0\",\"engine\":\"freebuff\",\"prompt_tokens\":42,\"tool_calls\":1,\"api_key\":\"sk-secret\",\"password\":\"hunter2\",\"authorization\":\"Bearer xyz\"}\n";
        std::fs::write(&path, line).unwrap();
        let rows = read_usage_rows_report(&root).0;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].prompt_tokens, 42);
        let out = serde_json::to_string(&rows[0]).unwrap();
        for needle in [
            "sk-secret",
            "hunter2",
            "Bearer xyz",
            "api_key",
            "password",
            "authorization",
        ] {
            assert!(
                !out.contains(needle),
                "secret field leaked: {needle} in {out}"
            );
        }
        let totals = totals_by_directory(&rows);
        let t = totals.values().next().unwrap();
        assert_eq!(t.prompt_tokens, 42);
        assert_eq!(t.estimate_label, "estimated");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn merged_peer_rows_sum_by_canonical_root() {
        let local = vec![row("C:/work/app", "c1", 100, 1)];
        let peer = vec![
            row("C:/work/app/", "p1", 40, 2),
            row("C:/work/other", "p2", 20, 0),
        ];
        let all = merge_usage_rows(&local, &peer);
        assert_eq!(all.len(), 3);
        let totals = totals_by_directory(&all);
        assert_eq!(totals.len(), 2);
        let key = if cfg!(windows) {
            "c:/work/app"
        } else {
            "C:/work/app"
        };
        let app = totals.get(key).expect("merged app root");
        assert_eq!(app.prompt_tokens, 140);
        assert_eq!(app.tool_calls, 3);
        assert_eq!(app.chats, 2);
        assert_eq!(app.estimate_label, "estimated");
    }
}
