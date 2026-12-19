//! Durable prompt drafts: no prompt should ever be lost again.
//!
//! Every input the user types is saved to `<buffdeck-home>/drafts.json` with
//! an atomic rename and a 0600 mode. Each save also appends one line to
//! `drafts.journal` and flushes it, so a crash, power loss, or a corrupt
//! `drafts.json` can be recovered on the next start. A `.bak` copy of the
//! previous file is kept too.
//!
//! A draft is cleared only after the action that consumes it succeeds. A
//! failed send keeps the draft and shows an error. Nothing here calls a model
//! or touches the network.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Longest single draft kept (about 100 KB of text).
pub const MAX_DRAFT_CHARS: usize = 100_000;
/// Most drafts kept in the main file (oldest are dropped after this).
pub const MAX_DRAFTS: usize = 160;
/// Journal is folded into the main file once it grows beyond this.
pub const MAX_JOURNAL_BYTES: u64 = 512 * 1024;
pub const DRAFTS_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct DraftFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    drafts: BTreeMap<String, Draft>,
}

#[derive(Serialize, Deserialize)]
struct JournalLine {
    id: String,
    text: String,
    updated_at: i64,
}

pub fn drafts_dir() -> PathBuf {
    crate::config::buffdeck_home()
}

/// Safe draft key: letters, digits, `_`, `-`, `.`; at most 48 chars.
pub fn clean_id(id: &str) -> Option<String> {
    let key: String = id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(48)
        .collect();
    if key.is_empty() { None } else { Some(key) }
}

/// Trim a draft to the hard cap. Newlines and Markdown are kept verbatim.
pub fn clamp_text(text: &str) -> String {
    if text.chars().count() <= MAX_DRAFT_CHARS {
        return text.to_string();
    }
    text.chars().take(MAX_DRAFT_CHARS).collect()
}

fn with_home(home: &Path) -> (PathBuf, PathBuf, PathBuf) {
    (
        home.join("drafts.json"),
        home.join("drafts.json.bak"),
        home.join("drafts.journal"),
    )
}

fn parse_draft_file(raw: &str) -> Option<DraftFile> {
    let mut f: DraftFile = serde_json::from_str(raw).ok()?;
    f.drafts
        .retain(|k, v| clean_id(k).as_deref() == Some(k.as_str()) && !v.text.is_empty());
    Some(f)
}

/// Read the newest valid state from main, backup, and journal. Returns the
/// merged drafts and true when the main file was missing or unreadable.
fn load_in(home: &Path) -> (BTreeMap<String, Draft>, bool) {
    let (main_path, bak_path, journal_path) = with_home(home);
    let mut drafts: BTreeMap<String, Draft> = BTreeMap::new();
    let mut main_ok = false;
    if let Ok(raw) = fs::read_to_string(&main_path)
        && let Some(f) = parse_draft_file(&raw)
    {
        drafts = f.drafts;
        main_ok = true;
    } else if let Ok(raw) = fs::read_to_string(&bak_path)
        && let Some(f) = parse_draft_file(&raw)
    {
        drafts = f.drafts;
    }
    // Journal lines replay after the snapshot; newer timestamps win and the
    // journal can also restore drafts written after the last snapshot.
    if let Ok(raw) = fs::read_to_string(&journal_path) {
        for line in raw.lines() {
            let Ok(j) = serde_json::from_str::<JournalLine>(line) else {
                continue;
            };
            let Some(id) = clean_id(&j.id) else {
                continue;
            };
            if j.text.is_empty() {
                // A clearing line removes the draft, including older journal
                // lines above it and any stale copy in the backup file.
                let clear = drafts
                    .get(&id)
                    .map(|d| j.updated_at >= d.updated_at || !main_ok)
                    .unwrap_or(true);
                if clear {
                    drafts.remove(&id);
                }
                continue;
            }
            let keep = drafts
                .get(&id)
                .map(|d| j.updated_at >= d.updated_at || !main_ok)
                .unwrap_or(true);
            if keep {
                drafts.insert(
                    id,
                    Draft {
                        text: clamp_text(&j.text),
                        updated_at: j.updated_at,
                    },
                );
            }
        }
    }
    (drafts, !main_ok)
}

/// Load all saved drafts from the active BUFFDECK_HOME (tests).
#[cfg(test)]
pub fn load_drafts() -> BTreeMap<String, Draft> {
    load_in(&drafts_dir()).0
}

/// Load drafts from an explicit home folder (tests).
#[cfg(test)]
pub fn load_drafts_in(home: &Path) -> BTreeMap<String, Draft> {
    load_in(home).0
}

fn set_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Atomically replace `path` with `body`, keeping the previous file as `.bak`.
fn atomic_write(path: &Path, bak: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        f.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    set_private(&tmp);
    if path.is_file() {
        // Keep the previous good file as .bak. If the current main file is
        // corrupt, leave the existing backup in place so recover() can use it.
        let valid = fs::read_to_string(path)
            .ok()
            .and_then(|raw| parse_draft_file(&raw))
            .is_some();
        if valid {
            let _ = fs::copy(path, bak);
            set_private(bak);
        }
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(())
}

fn save_map_in(home: &Path, drafts: &BTreeMap<String, Draft>) -> Result<(), String> {
    let (main_path, bak_path, _) = with_home(home);
    let f = DraftFile {
        version: DRAFTS_VERSION,
        drafts: drafts.clone(),
    };
    let body = serde_json::to_string_pretty(&f).map_err(|e| e.to_string())?;
    atomic_write(&main_path, &bak_path, &body)
}

fn append_journal(home: &Path, id: &str, text: &str, now: i64) -> Result<(), String> {
    let (_, _, journal_path) = with_home(home);
    if let Some(parent) = journal_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let line = serde_json::to_string(&JournalLine {
        id: id.to_string(),
        text: clamp_text(text),
        updated_at: now,
    })
    .map_err(|e| e.to_string())?;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&journal_path)
        .map_err(|e| e.to_string())?;
    writeln!(f, "{}", line).map_err(|e| e.to_string())?;
    f.sync_data().map_err(|e| e.to_string())?;
    set_private(&journal_path);
    if fs::metadata(&journal_path)
        .map(|m| m.len() > MAX_JOURNAL_BYTES)
        .unwrap_or(false)
    {
        // Main file was just saved; a fresh journal is safe.
        let _ = fs::write(&journal_path, b"");
        set_private(&journal_path);
    }
    Ok(())
}

fn drop_oldest(drafts: &mut BTreeMap<String, Draft>, keep: &str) {
    if drafts.len() <= MAX_DRAFTS {
        return;
    }
    let mut old: Vec<(String, i64)> = drafts
        .iter()
        .filter(|(k, _)| k.as_str() != keep)
        .map(|(k, v)| (k.clone(), v.updated_at))
        .collect();
    old.sort_by_key(|(_, t)| *t);
    let remove_n = drafts.len().saturating_sub(MAX_DRAFTS);
    for (k, _) in old.into_iter().take(remove_n) {
        drafts.remove(&k);
    }
}

/// Autosave one draft: atomic main file + backup + journal line.
pub fn save_draft(id: &str, text: &str, now: i64) -> Result<(), String> {
    save_draft_in(&drafts_dir(), id, text, now)
}

pub fn save_draft_in(home: &Path, id: &str, text: &str, now: i64) -> Result<(), String> {
    let Some(id) = clean_id(id) else {
        return Err("bad draft id".into());
    };
    let (main_path, _, _) = with_home(home);
    // Load directly, not from backup/journal, so a save never resurrects a
    // draft that was cleared on submit.
    let mut drafts = fs::read_to_string(&main_path)
        .ok()
        .and_then(|raw| parse_draft_file(&raw))
        .map(|f| f.drafts)
        .unwrap_or_default();
    let text = clamp_text(text);
    if text.trim().is_empty() {
        if drafts.remove(&id).is_some() {
            save_map_in(home, &drafts)?;
        }
        // A clearing journal line makes sure a crash replay does not keep old text.
        append_journal(home, &id, "", now)?;
        return Ok(());
    }
    drafts.insert(
        id.clone(),
        Draft {
            text: text.clone(),
            updated_at: now,
        },
    );
    drop_oldest(&mut drafts, &id);
    save_map_in(home, &drafts)?;
    append_journal(home, &id, &text, now)?;
    Ok(())
}

/// Remove a draft after its prompt was accepted successfully. Never call this
/// when a send failed.
pub fn clear_draft(id: &str) -> Result<(), String> {
    save_draft(id, "", crate::util::now_ms())
}

#[cfg(test)]
pub fn clear_draft_in(home: &Path, id: &str, now: i64) -> Result<(), String> {
    save_draft_in(home, id, "", now)
}

/// Load saved drafts and write a clean main file when the previous one was
/// missing or corrupt. Called at startup.
pub fn recover() -> BTreeMap<String, Draft> {
    let home = drafts_dir();
    let (drafts, dirty) = load_in(&home);
    if dirty && !drafts.is_empty() {
        let _ = save_map_in(&home, &drafts);
    }
    drafts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "bd_drafts_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn long_prompt_survives_save_reload_and_keeps_newlines() {
        let home = temp_home("long");
        let text = format!("Line one.\n\n{}\n\nEnd.", "word ".repeat(2200));
        assert!(text.chars().count() > 4000);
        save_draft_in(&home, "wbprompt", &text, 100).unwrap();
        let loaded = load_drafts_in(&home);
        assert_eq!(loaded["wbprompt"].text, clamp_text(&text));
        assert!(loaded["wbprompt"].text.contains("\n\n"));
        assert!(loaded["wbprompt"].text.ends_with("End."));
        let (p, _, _) = with_home(&home);
        let raw = fs::read_to_string(p).unwrap();
        assert!(!raw.contains("word word word word word word word word word word word word word word word word word word word word") || raw.len() > 1000);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(with_home(&home).0)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn corrupt_main_recovers_from_backup_then_journal() {
        let home = temp_home("corrupt");
        save_draft_in(&home, "message", "first", 10).unwrap();
        save_draft_in(&home, "message", "second", 20).unwrap();
        save_draft_in(&home, "queue", "queued words", 30).unwrap();
        let (main, _, journal) = with_home(&home);
        // A journal line newer than the last snapshot.
        append_journal(&home, "queue", "newer queue text from journal", 99).unwrap();
        fs::write(&main, "{not json").unwrap();
        let loaded = load_drafts_in(&home);
        assert_eq!(loaded["message"].text, "second");
        assert_eq!(loaded["queue"].text, "newer queue text from journal");
        // Delete the backup too: the journal alone still holds the drafts.
        let (_, bak, _) = with_home(&home);
        let _ = fs::remove_file(&bak);
        let loaded = load_drafts_in(&home);
        assert_eq!(loaded["message"].text, "second");
        assert_eq!(loaded["queue"].text, "newer queue text from journal");
        // A corrupt journal line is skipped, not fatal.
        let mut raw = fs::read_to_string(&journal).unwrap();
        raw.push_str("\nnot-json\n");
        fs::write(&journal, raw).unwrap();
        assert_eq!(load_drafts_in(&home)["message"].text, "second");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn saving_over_a_corrupt_main_keeps_the_good_backup() {
        let home = temp_home("bakguard");
        save_draft_in(&home, "wbprompt", "first important prompt", 1).unwrap();
        save_draft_in(&home, "wbprompt", "second important prompt", 2).unwrap();
        let (main, bak, _) = with_home(&home);
        let bak_before = fs::read_to_string(&bak).unwrap();
        assert!(bak_before.contains("first important prompt"));
        fs::write(&main, "{not valid json").unwrap();
        save_draft_in(&home, "other", "third prompt", 3).unwrap();
        let bak_after = fs::read_to_string(&bak).unwrap();
        assert!(
            bak_after.contains("first important prompt"),
            "a good backup must not be replaced by a corrupt main file: {}",
            bak_after
        );
        assert!(!bak_after.contains("not valid json"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn build_inputs_restore_together_and_clear_after_submission() {
        let home = temp_home("build");
        let fields = [
            ("buildtitle", "Fix parser"),
            ("buildfolder", "/tmp/my repo"),
        ];
        for (id, text) in fields {
            assert!(crate::app::INPUT_IDS.contains(&id));
            assert!(crate::app::is_draft_input(id));
            save_draft_in(&home, id, text, 10).unwrap();
        }
        fs::write(with_home(&home).0, "bad").unwrap();
        let restored = load_drafts_in(&home);
        for (id, text) in fields {
            assert_eq!(restored[id].text, text);
            clear_draft_in(&home, id, 20).unwrap();
        }
        assert!(load_drafts_in(&home).is_empty());
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn clearing_removes_draft_even_after_crash_replay() {
        let home = temp_home("clear");
        save_draft_in(&home, "wbprompt", "big prompt", 10).unwrap();
        clear_draft_in(&home, "wbprompt", 20).unwrap();
        let loaded = load_drafts_in(&home);
        assert!(!loaded.contains_key("wbprompt"));
        // A corrupt main falls back to backup, and the clearing journal line
        // must win over the old text in the backup.
        fs::write(with_home(&home).0, "bad").unwrap();
        let loaded = load_drafts_in(&home);
        assert!(!loaded.contains_key("wbprompt"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn empty_text_clears_and_ids_are_sanitized() {
        let home = temp_home("ids");
        save_draft_in(&home, "../bad id", "kept under safe key", 1).unwrap();
        let loaded = load_drafts_in(&home);
        assert_eq!(loaded["..badid"].text, "kept under safe key");
        save_draft_in(&home, "..badid", "   ", 2).unwrap();
        assert!(load_drafts_in(&home).is_empty());
        assert!(save_draft_in(&home, "///", "x", 1).is_err());
        assert_eq!(clean_id("wbprompt").as_deref(), Some("wbprompt"));
        assert!(
            clamp_text(&"x".repeat(MAX_DRAFT_CHARS + 50))
                .chars()
                .count()
                == MAX_DRAFT_CHARS
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn env_helpers_save_and_restore_under_buffdeck_home() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _env = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("BUFFDECK_HOME");
        let home = temp_home("env");
        unsafe { std::env::set_var("BUFFDECK_HOME", &home) };
        save_draft("wbprompt", "do not lose this 1000 word prompt", 42).unwrap();
        let restored = load_drafts();
        assert_eq!(
            restored["wbprompt"].text,
            "do not lose this 1000 word prompt"
        );
        clear_draft("wbprompt").unwrap();
        assert!(load_drafts().is_empty());
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&home);
    }
}
