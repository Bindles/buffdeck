//! Saved goal templates (DP-B5 / AM-B1).
//!
//! A goal template stores a short project goal and an optional list of task
//! titles. Applying a template starts a build with a plan task and adds the
//! template tasks as pending work on that build. Templates live in
//! `<buffdeck_home>/goal_templates.json` as a JSON array, written with mode
//! 0600 through a temp file and a rename. They are local to this PC.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const GOAL_TEMPLATES_FILE: &str = "goal_templates.json";
pub const MAX_GOAL_TEMPLATES: usize = 50;
pub const MAX_TEMPLATE_TASKS: usize = 12;
pub const TEMPLATE_ID_MAX_CHARS: usize = 32;
pub const TEMPLATE_NAME_MAX_CHARS: usize = 60;
pub const TEMPLATE_TASK_MAX_CHARS: usize = 120;

/// Serializes read-modify-write updates inside one process. The CLI edits the
/// same file directly, so a running app reloads from disk on each read.
static GOAL_TEMPLATES_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalTemplate {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub tasks: Vec<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

pub fn goal_templates_path() -> PathBuf {
    crate::config::buffdeck_home().join(GOAL_TEMPLATES_FILE)
}

fn collapse(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Validate and normalize a template id: lowercase letters, digits, `-` and
/// `_`, starting with a letter or digit, at most 32 characters.
pub fn normalize_id(raw: &str) -> Result<String, String> {
    let id = raw.trim().to_ascii_lowercase();
    if id.is_empty() {
        return Err("goal template id is empty".into());
    }
    if id.chars().count() > TEMPLATE_ID_MAX_CHARS {
        return Err(format!(
            "goal template id is too long (max {} characters)",
            TEMPLATE_ID_MAX_CHARS
        ));
    }
    if !id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "goal template id must use letters, digits, '-' or '_' and start with a letter or digit"
                .into(),
        );
    }
    Ok(id)
}

/// Normalize a display name. Empty names fall back to the template id.
/// Secret redaction runs before the length check so a saved value always
/// passes the same check when it is read back from disk.
pub fn normalize_name(raw: &str, fallback_id: &str) -> Result<String, String> {
    let base = collapse(raw);
    let base = if base.is_empty() {
        fallback_id.trim().to_string()
    } else {
        base
    };
    let name = collapse(&crate::control::redact_secrets(&base));
    if name.is_empty() {
        return Err("goal template name is empty".into());
    }
    if name.chars().count() > TEMPLATE_NAME_MAX_CHARS {
        return Err(format!(
            "goal template name is too long (max {} characters)",
            TEMPLATE_NAME_MAX_CHARS
        ));
    }
    Ok(name)
}

/// Normalize and validate the short goal (same limit as goal-to-project).
/// Redaction runs before the length check so save and load always agree.
pub fn normalize_goal(raw: &str) -> Result<String, String> {
    let goal = collapse(&crate::control::redact_secrets(&collapse(raw)));
    if goal.is_empty() {
        return Err("goal template needs a short goal".into());
    }
    if goal.chars().count() > crate::project::GOAL_MAX_CHARS {
        return Err(format!(
            "goal template goal is too long (max {} characters)",
            crate::project::GOAL_MAX_CHARS
        ));
    }
    Ok(goal)
}

/// Normalize and validate template task titles: at most 12, each at most 120
/// characters, trimmed, whitespace-collapsed, secret-redacted and de-duplicated
/// without regard to case. Redaction runs before length checks so a saved
/// template always survives a reload.
pub fn normalize_tasks(raw: &[String]) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for item in raw {
        let task = collapse(&crate::control::redact_secrets(&collapse(item)));
        if task.is_empty() {
            return Err("goal template task is empty".into());
        }
        if task.chars().count() > TEMPLATE_TASK_MAX_CHARS {
            return Err(format!(
                "goal template task is too long (max {} characters)",
                TEMPLATE_TASK_MAX_CHARS
            ));
        }
        let key = task.to_lowercase();
        if out.iter().any(|t| t.to_lowercase() == key) {
            continue;
        }
        out.push(task);
        if out.len() > MAX_TEMPLATE_TASKS {
            return Err(format!(
                "goal template has too many tasks (max {})",
                MAX_TEMPLATE_TASKS
            ));
        }
    }
    Ok(out)
}

fn sanitize_for_load(list: Vec<GoalTemplate>) -> Vec<GoalTemplate> {
    let mut out: Vec<GoalTemplate> = Vec::new();
    for t in list {
        if out.len() >= MAX_GOAL_TEMPLATES {
            break;
        }
        let Ok(id) = normalize_id(&t.id) else {
            continue;
        };
        if out.iter().any(|x| x.id == id) {
            continue;
        }
        let Ok(name) = normalize_name(&t.name, &id) else {
            continue;
        };
        let Ok(goal) = normalize_goal(&t.goal) else {
            continue;
        };
        let Ok(tasks) = normalize_tasks(&t.tasks) else {
            continue;
        };
        let created = if t.created_at > 0 {
            t.created_at
        } else {
            t.updated_at.max(0)
        };
        let updated = if t.updated_at > 0 {
            t.updated_at
        } else {
            created
        };
        out.push(GoalTemplate {
            id,
            name,
            goal,
            tasks,
            created_at: created,
            updated_at: updated.max(created),
        });
    }
    out
}

static TEMPLATES_CACHE: crate::util::TextCache<Vec<GoalTemplate>> = crate::util::TextCache::new();

/// Read the template list from `path`. A missing or corrupt file gives an
/// empty list; invalid entries and duplicates are dropped. The file text is
/// re-read on every call (so CLI edits show at once) and the JSON parse +
/// sanitize step is cached while the bytes are unchanged.
pub fn load_from(path: &Path) -> Vec<GoalTemplate> {
    TEMPLATES_CACHE.get(path, |text| {
        let Some(raw) = text else {
            return Vec::new();
        };
        match serde_json::from_str::<Vec<GoalTemplate>>(raw) {
            Ok(list) => sanitize_for_load(list),
            Err(_) => Vec::new(),
        }
    })
}

pub fn list() -> Vec<GoalTemplate> {
    load_from(&goal_templates_path())
}

/// Write the list through a temp file and a rename, with mode 0600.
pub fn save_to(path: &Path, list: &[GoalTemplate]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create folder: {}", e))?;
    }
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(".tmp.{}", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let write = || -> Result<(), String> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts
            .open(&tmp)
            .map_err(|e| format!("cannot write goal templates: {}", e))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("cannot write goal templates: {}", e))?;
        let _ = f.sync_all();
        drop(f);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, path).map_err(|e| format!("cannot save goal templates: {}", e))
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Look up one template by id (case-insensitive). A missing template gives a
/// clear error.
pub fn get_from(path: &Path, raw_id: &str) -> Result<GoalTemplate, String> {
    let id = normalize_id(raw_id)?;
    load_from(path)
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| format!("goal template '{}' not found", id))
}

pub fn get(raw_id: &str) -> Result<GoalTemplate, String> {
    get_from(&goal_templates_path(), raw_id)
}

/// Create or replace one template. New templates are refused at the 50
/// template cap; replacing an existing template keeps its creation time.
pub fn save_template_to(
    path: &Path,
    raw_id: &str,
    raw_name: &str,
    raw_goal: &str,
    raw_tasks: &[String],
    now: i64,
) -> Result<(GoalTemplate, bool), String> {
    let id = normalize_id(raw_id)?;
    let name = normalize_name(raw_name, &id)?;
    let goal = normalize_goal(raw_goal)?;
    let tasks = normalize_tasks(raw_tasks)?;
    let now = if now > 0 { now } else { crate::util::now_ms() };
    let _guard = GOAL_TEMPLATES_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut list = load_from(path);
    if let Some(existing) = list.iter_mut().find(|t| t.id == id) {
        existing.name = name;
        existing.goal = goal;
        existing.tasks = tasks;
        existing.updated_at = now.max(existing.updated_at).max(existing.created_at);
        let saved = existing.clone();
        save_to(path, &list)?;
        return Ok((saved, false));
    }
    if list.len() >= MAX_GOAL_TEMPLATES {
        return Err(format!(
            "goal template limit reached (max {})",
            MAX_GOAL_TEMPLATES
        ));
    }
    let tpl = GoalTemplate {
        id,
        name,
        goal,
        tasks,
        created_at: now,
        updated_at: now,
    };
    list.push(tpl.clone());
    save_to(path, &list)?;
    Ok((tpl, true))
}

pub fn save_template(
    raw_id: &str,
    raw_name: &str,
    raw_goal: &str,
    raw_tasks: &[String],
    now: i64,
) -> Result<(GoalTemplate, bool), String> {
    save_template_to(
        &goal_templates_path(),
        raw_id,
        raw_name,
        raw_goal,
        raw_tasks,
        now,
    )
}

/// Remove one template. Returns false when the id did not exist.
pub fn remove_from(path: &Path, raw_id: &str) -> Result<bool, String> {
    let id = normalize_id(raw_id)?;
    let _guard = GOAL_TEMPLATES_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut list = load_from(path);
    let before = list.len();
    list.retain(|t| t.id != id);
    if list.len() == before {
        return Ok(false);
    }
    save_to(path, &list)?;
    Ok(true)
}

pub fn remove(raw_id: &str) -> Result<bool, String> {
    remove_from(&goal_templates_path(), raw_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "bd_goal_templates_{}_{}_{}",
            tag,
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validation_normalizes_and_rejects_bad_values() {
        assert_eq!(normalize_id(" Notes-App ").unwrap(), "notes-app");
        assert_eq!(normalize_id("a_1").unwrap(), "a_1");
        for bad in [
            "",
            "   ",
            "-leading",
            "_leading",
            "has space",
            "a/b",
            "a.b",
            "../escape",
            &"x".repeat(TEMPLATE_ID_MAX_CHARS + 1),
        ] {
            assert!(normalize_id(bad).is_err(), "{bad:?}");
        }
        assert_eq!(
            normalize_id(&"x".repeat(TEMPLATE_ID_MAX_CHARS))
                .unwrap()
                .len(),
            TEMPLATE_ID_MAX_CHARS
        );

        assert_eq!(normalize_name("  My   App ", "my-app").unwrap(), "My App");
        assert_eq!(normalize_name("   ", "my-app").unwrap(), "my-app");
        assert!(normalize_name(&"n".repeat(TEMPLATE_NAME_MAX_CHARS + 1), "x").is_err());

        assert_eq!(
            normalize_goal("  Build   a notes app  ").unwrap(),
            "Build a notes app"
        );
        assert!(
            normalize_goal("   ")
                .unwrap_err()
                .contains("needs a short goal")
        );
        assert!(
            normalize_goal(&"g".repeat(crate::project::GOAL_MAX_CHARS + 1))
                .unwrap_err()
                .contains("too long")
        );

        let raw = vec![
            "  First   task ".to_string(),
            "first task".to_string(),
            "Second task".to_string(),
            "".to_string(),
        ];
        assert!(normalize_tasks(&raw).unwrap_err().contains("empty"));
        let ok = normalize_tasks(&raw[..3]).unwrap();
        assert_eq!(ok, vec!["First task", "Second task"]);
        assert!(
            normalize_tasks(&["t".repeat(TEMPLATE_TASK_MAX_CHARS + 1)])
                .unwrap_err()
                .contains("too long")
        );
        let too_many: Vec<String> = (0..=MAX_TEMPLATE_TASKS)
            .map(|i| format!("task {i}"))
            .collect();
        assert!(
            normalize_tasks(&too_many)
                .unwrap_err()
                .contains("too many tasks")
        );

        // Secrets are redacted before a template is stored.
        let (name, goal, tasks) = (
            normalize_name("token=abc123 notes", "id").unwrap(),
            normalize_goal("use key sk-abcdefghijklmnopqrstuvwx now").unwrap(),
            normalize_tasks(&["password: hunter2".to_string()]).unwrap(),
        );
        for value in [&name, &goal, &tasks[0]] {
            assert!(value.contains("[redacted]"), "{value}");
        }
        assert!(!goal.contains("sk-abcdefghijklmnopqrstuvwx"), "{goal}");
        assert!(!tasks[0].contains("hunter2"), "{tasks:?}");
    }

    #[test]
    fn redaction_runs_before_limits_and_round_trips_through_disk() {
        // Redaction can make text longer (`password: x` -> `password: [redacted]`).
        // Limits must apply to the redacted form, or a save would succeed and
        // the next load would silently drop the template.
        let heavy_goal = vec!["password: x"; 80].join(" ");
        assert!(heavy_goal.chars().count() <= crate::project::GOAL_MAX_CHARS);
        let err = normalize_goal(&heavy_goal).unwrap_err();
        assert!(err.contains("too long"), "{err}");

        let heavy_name = "password: x password: x password: x";
        assert!(heavy_name.chars().count() <= TEMPLATE_NAME_MAX_CHARS);
        let err = normalize_name(heavy_name, "id").unwrap_err();
        assert!(err.contains("too long"), "{err}");

        let heavy_task = vec!["password: x"; 6].join(" ");
        assert!(heavy_task.chars().count() <= TEMPLATE_TASK_MAX_CHARS);
        let err = normalize_tasks(&[heavy_task]).unwrap_err();
        assert!(err.contains("too long"), "{err}");

        let dir = temp_root("redact_roundtrip");
        let path = dir.join(GOAL_TEMPLATES_FILE);
        let (saved, created) = save_template_to(
            &path,
            "secrets",
            "token=abc123",
            "use password: hunter2 and key sk-abcdefghijklmnopqrstuvwx",
            &[
                "Authorization: Bearer abc.def.ghi".into(),
                "code 123456".into(),
            ],
            42,
        )
        .unwrap();
        assert!(created);
        for leaked in [
            "abc123",
            "hunter2",
            "sk-abcdefghijklmnopqrstuvwx",
            "abc.def.ghi",
            "123456",
        ] {
            assert!(
                !saved.name.contains(leaked)
                    && !saved.goal.contains(leaked)
                    && saved.tasks.iter().all(|t| !t.contains(leaked)),
                "{leaked} leaked in {saved:?}"
            );
        }
        assert!(saved.goal.contains("[redacted]"), "{saved:?}");
        let loaded = load_from(&path);
        assert_eq!(
            loaded,
            vec![saved.clone()],
            "saved template did not round-trip"
        );
        assert_eq!(get_from(&path, "secrets").unwrap(), saved);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_saves_updates_lists_removes_and_keeps_owner_only_file() {
        let dir = temp_root("store");
        let path = dir.join(GOAL_TEMPLATES_FILE);
        assert!(load_from(&path).is_empty());

        let (first, created) = save_template_to(
            &path,
            "notes",
            "",
            "  Make   a notes app ",
            &["Add list".into(), "Add save".into()],
            1000,
        )
        .unwrap();
        assert!(created);
        assert_eq!(first.id, "notes");
        assert_eq!(first.name, "notes");
        assert_eq!(first.goal, "Make a notes app");
        assert_eq!(first.tasks, vec!["Add list", "Add save"]);
        assert_eq!(first.created_at, 1000);
        assert_eq!(first.updated_at, 1000);

        let raw: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw.as_array().unwrap().len(), 1);
        assert_eq!(raw[0]["id"], "notes");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let (updated, created) = save_template_to(
            &path,
            "NOTES",
            "Notes App",
            "Make a better notes app",
            &["Add search".into()],
            2000,
        )
        .unwrap();
        assert!(!created);
        assert_eq!(updated.name, "Notes App");
        assert_eq!(updated.goal, "Make a better notes app");
        assert_eq!(updated.tasks, vec!["Add search"]);
        assert_eq!(updated.created_at, 1000);
        assert_eq!(updated.updated_at, 2000);
        assert_eq!(load_from(&path).len(), 1);

        let got = get_from(&path, " NOTES ").unwrap();
        assert_eq!(got.id, "notes");
        assert!(
            get_from(&path, "missing")
                .unwrap_err()
                .contains("not found")
        );
        assert!(get_from(&path, "../bad").is_err());

        save_template_to(&path, "second", "Second", "Second goal", &[], 2500).unwrap();
        assert_eq!(load_from(&path).len(), 2);
        assert!(remove_from(&path, "notes").unwrap());
        assert!(!remove_from(&path, "notes").unwrap());
        let ids: Vec<String> = load_from(&path).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, vec!["second"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_caps_count_and_survives_corrupt_or_partial_files() {
        let dir = temp_root("caps");
        let path = dir.join(GOAL_TEMPLATES_FILE);
        for i in 0..MAX_GOAL_TEMPLATES {
            save_template_to(
                &path,
                &format!("tpl-{i}"),
                &format!("Template {i}"),
                &format!("Goal {i}"),
                &[],
                i as i64 + 1,
            )
            .unwrap();
        }
        let err = save_template_to(&path, "over", "Over", "Over goal", &[], 999).unwrap_err();
        assert!(err.contains("limit reached"), "{err}");
        assert_eq!(load_from(&path).len(), MAX_GOAL_TEMPLATES);
        // Updating an existing template is still allowed at the cap.
        assert!(save_template_to(&path, "tpl-0", "Template 0", "New goal", &[], 5000).is_ok());
        assert_eq!(get_from(&path, "tpl-0").unwrap().goal, "New goal");
        assert!(remove_from(&path, "tpl-0").is_ok());
        assert!(save_template_to(&path, "over", "Over", "Over goal", &[], 999).is_ok());

        // Corrupt JSON reads as empty, and invalid or duplicate entries are dropped.
        fs::write(&path, "{not json").unwrap();
        assert!(load_from(&path).is_empty());
        let mixed = vec![
            GoalTemplate {
                id: "Good".into(),
                name: " ".into(),
                goal: "  Do   the thing ".into(),
                tasks: vec![" One ".into(), "one".into(), "Two".into()],
                created_at: 10,
                updated_at: 20,
            },
            GoalTemplate {
                id: "good".into(),
                name: "Duplicate".into(),
                goal: "ignored".into(),
                tasks: vec![],
                created_at: 1,
                updated_at: 1,
            },
            GoalTemplate {
                id: "../bad".into(),
                name: "Bad".into(),
                goal: "ignored".into(),
                tasks: vec![],
                created_at: 1,
                updated_at: 1,
            },
            GoalTemplate {
                id: "nog".into(),
                name: "No goal".into(),
                goal: "  ".into(),
                tasks: vec![],
                created_at: 1,
                updated_at: 1,
            },
            GoalTemplate {
                id: "badtask".into(),
                name: "Bad task".into(),
                goal: "goal".into(),
                tasks: vec!["x".repeat(TEMPLATE_TASK_MAX_CHARS + 1)],
                created_at: 1,
                updated_at: 1,
            },
        ];
        save_to(&path, &mixed).unwrap();
        let list = load_from(&path);
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].id, "good");
        assert_eq!(list[0].name, "good");
        assert_eq!(list[0].goal, "Do the thing");
        assert_eq!(list[0].tasks, vec!["One", "Two"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
