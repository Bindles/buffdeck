//! Backup, import, and reset of the BuffDeck setup (`ROADMAP.md` item 25).
//!
//! A backup is one JSON file with the saved settings and, optionally, the
//! message log. Credential-like keys are stripped, and `msg_key` is left out
//! unless the user asks for it. Reset removes only the listed state files in
//! `<buffdeck_home>`; CLI profiles and credentials live elsewhere and stay.

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Current backup format version.
pub const BACKUP_VERSION: u32 = 1;

/// Keys that are always removed from an exported backup (lower-case compare).
const ALWAYS_SECRET: [&str; 5] = ["token", "ctl_token", "password", "secret", "api_key"];

/// Files in `<buffdeck_home>` that RESET removes. `profiles/`, `inbox/`,
/// `logs/`, and anything outside the home folder are never touched.
pub const RESET_FILES: [&str; 10] = [
    "settings.json",
    "messages.json",
    "ui_state.json",
    "restore.json",
    "history_meta.json",
    "rules.json",
    "templates.json",
    "peers.json",
    "cli_version.json",
    "crash.marker",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub exported_at: i64,
    pub settings: Value,
    #[serde(default)]
    pub messages: Option<Value>,
}

/// Build the pretty-printed backup text from the raw settings and message log.
/// `msg_key` is removed unless `include_msg_key` is true; token, password,
/// secret, and api_key keys are always removed, at every depth.
pub fn export_text(
    settings_json: &str,
    messages_json: Option<&str>,
    include_msg_key: bool,
    now_ms: i64,
) -> Result<String, String> {
    let mut settings: Value = serde_json::from_str(settings_json)
        .map_err(|e| format!("settings.json is not valid JSON: {e}"))?;
    if !settings.is_object() {
        return Err("settings.json must contain a JSON object".into());
    }
    strip_secrets(&mut settings, include_msg_key);
    let messages = match messages_json {
        Some(text) => {
            let mut value: Value = serde_json::from_str(text)
                .map_err(|e| format!("messages.json is not valid JSON: {e}"))?;
            if !value.is_object() {
                return Err("messages.json must contain a JSON object".into());
            }
            strip_secrets(&mut value, include_msg_key);
            Some(value)
        }
        None => None,
    };
    let backup = Backup {
        version: BACKUP_VERSION,
        exported_at: now_ms,
        settings,
        messages,
    };
    serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())
}

/// Remove credential-like keys from a JSON value in place. Returns true when
/// anything was removed.
fn strip_secrets(value: &mut Value, include_msg_key: bool) -> bool {
    let mut removed = false;
    match value {
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                let lower = key.to_ascii_lowercase();
                let secret = ALWAYS_SECRET.contains(&lower.as_str())
                    || (lower == "msg_key" && !include_msg_key);
                if secret {
                    map.remove(&key);
                    removed = true;
                } else if let Some(child) = map.get_mut(&key) {
                    removed |= strip_secrets(child, include_msg_key);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                removed |= strip_secrets(item, include_msg_key);
            }
        }
        _ => {}
    }
    removed
}

/// Parse and validate a backup file before IMPORT SETUP applies it.
pub fn parse_import(text: &str) -> Result<Backup, String> {
    let backup: Backup =
        serde_json::from_str(text).map_err(|e| format!("not a BuffDeck backup file: {e}"))?;
    if backup.version == 0 || backup.version > BACKUP_VERSION {
        return Err(format!(
            "unsupported backup version {} (this BuffDeck reads version {})",
            backup.version, BACKUP_VERSION
        ));
    }
    if !backup.settings.is_object() {
        return Err("backup settings must be a JSON object".into());
    }
    if let Some(messages) = &backup.messages
        && !messages.is_object()
    {
        return Err("backup messages must be a JSON object".into());
    }
    Ok(backup)
}

fn short(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let mut out: String = text.chars().take(60).collect();
    if text.chars().count() > 60 {
        out.push('…');
    }
    out
}

/// Human lines for what IMPORT SETUP will change. Lists only known setup
/// keys; `msg_key` values are never printed.
pub fn diff_summary(current_settings: &Value, imported_settings: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    let cur = current_settings.as_object();
    let imp = imported_settings.as_object();
    let (Some(cur), Some(imp)) = (cur, imp) else {
        return vec!["settings will be replaced".into()];
    };
    let keys = [
        "theme",
        "machine_name",
        "labels",
        "peers",
        "removed_peers",
        "share_fleet",
        "layout",
        "layout_version",
    ];
    for key in keys {
        let a = cur.get(key);
        let b = imp.get(key);
        if a == b {
            continue;
        }
        let line = match (a, b) {
            (_, None) => format!("{key}: will be removed"),
            (None, Some(new)) => format!("{key}: set to {}", short(new)),
            (Some(old), Some(new)) => {
                if matches!(key, "labels" | "peers" | "removed_peers" | "layout")
                    && old.is_array()
                    && new.is_array()
                {
                    format!(
                        "{key}: {} item(s) -> {} item(s)",
                        old.as_array().map(Vec::len).unwrap_or(0),
                        new.as_array().map(Vec::len).unwrap_or(0)
                    )
                } else {
                    format!("{key}: {} -> {}", short(old), short(new))
                }
            }
        };
        lines.push(line);
        if lines.len() >= 12 {
            lines.push("… more changes".into());
            break;
        }
    }
    lines
}

/// Timestamped backup file name in `dir` (local time).
pub fn backup_path(dir: &Path, now_ms: i64) -> PathBuf {
    let stamp = DateTime::from_timestamp_millis(now_ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_else(|| format!("{now_ms}"));
    dir.join(format!("buffdeck-backup-{stamp}.json"))
}

/// Remove the saved state files in `home` listed in [`RESET_FILES`]. Returns
/// the names that were actually removed. Missing files are skipped. Anything
/// else in `home` (profiles, inbox, logs, other files) stays.
pub fn reset_files(home: &Path) -> Result<Vec<String>, String> {
    let mut removed = Vec::new();
    for name in RESET_FILES {
        let path = home.join(name);
        match fs::remove_file(&path) {
            Ok(()) => removed.push(name.to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("could not remove {}: {}", path.display(), e)),
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_backup_test_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn export_excludes_msg_key_by_default_and_includes_when_ticked() {
        let settings = r#"{"machine_name":"PC-A","msg_key":"secret-shared-key","theme":"neon"}"#;
        let without = export_text(settings, None, false, 1_700_000_000_000).unwrap();
        assert!(!without.contains("secret-shared-key"));
        assert!(!without.contains("msg_key"));
        assert!(without.contains("PC-A"));
        let backup = parse_import(&without).unwrap();
        assert_eq!(backup.version, BACKUP_VERSION);
        assert_eq!(backup.exported_at, 1_700_000_000_000);
        assert!(backup.messages.is_none());

        let with = export_text(settings, None, true, 1_700_000_000_000).unwrap();
        assert!(with.contains("secret-shared-key"));
        let backup = parse_import(&with).unwrap();
        assert_eq!(backup.settings["msg_key"], "secret-shared-key");
    }

    #[test]
    fn strips_credentials_recursively() {
        let settings = r#"{
            "machine_name": "PC-A",
            "token": "t1",
            "nested": {"password": "p1", "keep": 1, "CTL_TOKEN": "t2"},
            "list": [{"secret": "s1", "api_key": "k1", "name": "ok"}]
        }"#;
        let messages = r#"{"log": [{"id": "a", "text": "hi"}], "token": "t3", "msg_key": "mk"}"#;
        let text = export_text(settings, Some(messages), false, 1).unwrap();
        for secret in ["t1", "p1", "t2", "s1", "k1", "t3", "mk"] {
            assert!(!text.contains(secret), "secret {secret} leaked into export");
        }
        assert!(text.contains("PC-A"));
        assert!(text.contains("\"keep\": 1"));
        assert!(text.contains("\"name\": \"ok\""));
        let backup = parse_import(&text).unwrap();
        assert!(backup.messages.is_some());
    }

    #[test]
    fn import_validation_errors() {
        for bad in [
            "not json",
            r#"{"version":0,"exported_at":1,"settings":{}}"#,
            r#"{"version":99,"exported_at":1,"settings":{}}"#,
            r#"{"version":1,"exported_at":1,"settings":[]}"#,
            r#"{"version":1,"exported_at":1,"settings":{},"messages":"x"}"#,
        ] {
            assert!(parse_import(bad).is_err(), "must reject: {bad}");
        }
        assert!(export_text("[]", None, false, 1).is_err());
        assert!(export_text("{bad", None, false, 1).is_err());
        assert!(export_text("{}", Some("[]"), false, 1).is_err());
    }

    #[test]
    fn diff_summary_lists_changes_without_msg_key() {
        let cur = json!({
            "theme": "neon",
            "machine_name": "PC-A",
            "labels": ["A", "B"],
            "share_fleet": true,
            "msg_key": "old-secret"
        });
        let imp = json!({
            "theme": "daylight",
            "machine_name": "PC-A",
            "labels": ["A", "B", "C"],
            "share_fleet": true,
            "msg_key": "new-secret"
        });
        let lines = diff_summary(&cur, &imp);
        assert_eq!(
            lines,
            vec![
                "theme: neon -> daylight".to_string(),
                "labels: 2 item(s) -> 3 item(s)".to_string()
            ]
        );
        let text = lines.join("\n");
        assert!(!text.contains("secret"));
        assert!(diff_summary(&cur, &cur).is_empty());
        let removed = diff_summary(&cur, &json!({ "theme": "neon" }));
        assert!(removed.iter().any(|l| l.contains("will be removed")));
    }

    #[test]
    fn backup_path_uses_local_timestamp() {
        let dir = Path::new("/tmp/buffdeck");
        let path = backup_path(dir, 1_700_000_000_000);
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("buffdeck-backup-"));
        assert!(name.ends_with(".json"));
        assert_eq!(name.len(), "buffdeck-backup-YYYYMMDD-HHMMSS.json".len());
        let dt = DateTime::from_timestamp_millis(1_700_000_000_000)
            .unwrap()
            .with_timezone(&Local);
        assert_eq!(
            name,
            format!("buffdeck-backup-{}.json", dt.format("%Y%m%d-%H%M%S"))
        );
    }

    #[test]
    fn reset_files_removes_only_listed_files() {
        let home = temp_dir("reset");
        for name in RESET_FILES {
            fs::write(home.join(name), "x").unwrap();
        }
        fs::create_dir_all(home.join("profiles/p1")).unwrap();
        fs::write(home.join("profiles/p1/auth.json"), "keep").unwrap();
        fs::create_dir_all(home.join("inbox/m1")).unwrap();
        fs::write(home.join("inbox/m1/file.txt"), "keep").unwrap();
        fs::create_dir_all(home.join("logs")).unwrap();
        fs::write(home.join("logs/buffdeck.log"), "keep").unwrap();
        fs::write(home.join("other.txt"), "keep").unwrap();

        let removed = reset_files(&home).unwrap();
        assert_eq!(removed.len(), RESET_FILES.len());
        for name in RESET_FILES {
            assert!(!home.join(name).exists(), "{name} must be removed");
            assert!(removed.contains(&name.to_string()));
        }
        assert!(home.join("profiles/p1/auth.json").exists());
        assert!(home.join("inbox/m1/file.txt").exists());
        assert!(home.join("logs/buffdeck.log").exists());
        assert!(home.join("other.txt").exists());

        // A second reset is fine and removes nothing.
        assert!(reset_files(&home).unwrap().is_empty());
        let _ = fs::remove_dir_all(&home);
    }
}
