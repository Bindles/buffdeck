//! fbacct: move Freebuff Desktop project folders between accounts.
//!
//! Freebuff Desktop keeps one `accountId` for each project in
//! `~/.config/freebuff-desktop/state.json`. It refuses to open a local folder
//! that belongs to another account ("This folder belongs to a different
//! account or environment"). This tool lists those owners and rewrites the
//! `accountId` for local projects, so they open on the signed-in account or
//! on another account you name.
//!
//! The state file is read from disk on every open by Freebuff Desktop, so a
//! change works at once and needs no restart. The old file is kept at
//! `state.json.fbacct.bak`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const API_HOST: &str = "https://www.codebuff.com";
const STATE_ENV: &str = "FREEBUFF_DESKTOP_STATE";

const HELP: &str = "\
fbacct - move Freebuff Desktop projects between accounts

Usage:
  fbacct                         Show the signed-in account and project owners
  fbacct status                  Same as above
  fbacct accounts                List known account IDs
  fbacct claim <project>...      Move named projects to the signed-in account
  fbacct claim --all             Move every local project owned by another account
  fbacct claim ... --to <acct>   Move to another account (ID, unique prefix, or 'current')
  fbacct claim ... --dry-run     Show what would change and write nothing

A project can be named by its name (freebuff-xl), its folder path, or its
folder ID. Only local folders can change account: cloud projects belong to
their server account. Use --all to move every local folder that another
account owns.

Freebuff Desktop reads state.json from disk for each open, so no restart is
needed. The previous file is saved at state.json.fbacct.bak.

Environment:
  FREEBUFF_DESKTOP_STATE   Override the state.json path
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(RunError::Help(text)) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(RunError::Fail(msg)) => {
            eprintln!("fbacct: {msg}");
            ExitCode::FAILURE
        }
    }
}

enum RunError {
    Help(&'static str),
    Fail(String),
}

impl From<String> for RunError {
    fn from(value: String) -> Self {
        RunError::Fail(value)
    }
}

fn run(args: &[String]) -> Result<(), RunError> {
    let Some(cmd) = args.first() else {
        return cmd_status(&state_path()?).map_err(RunError::Fail);
    };
    match cmd.as_str() {
        "help" | "-h" | "--help" => Err(RunError::Help(HELP)),
        "status" | "list" | "ls" => cmd_status(&state_path()?).map_err(RunError::Fail),
        "accounts" => cmd_accounts(&state_path()?).map_err(RunError::Fail),
        "claim" | "move" | "set" => {
            let rest = &args[1..];
            if rest.iter().any(|a| a == "-h" || a == "--help") {
                return Err(RunError::Help(HELP));
            }
            cmd_claim(&state_path()?, rest).map_err(RunError::Fail)
        }
        other => Err(RunError::Fail(format!(
            "unknown command '{other}'. Run 'fbacct --help'."
        ))),
    }
}

fn state_path() -> Result<PathBuf, String> {
    if let Ok(custom) = env::var(STATE_ENV) {
        let custom = custom.trim().to_string();
        if !custom.is_empty() {
            return Ok(PathBuf::from(custom));
        }
    }
    let config_dir = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .ok_or_else(|| format!("cannot find the config folder; set {STATE_ENV}"))?;
    Ok(config_dir.join("freebuff-desktop").join("state.json"))
}

fn load_state(path: &Path) -> Result<(String, serde_json::Value), String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} is not valid JSON: {e}", path.display()))?;
    Ok((text, value))
}

fn current_account(value: &serde_json::Value) -> Option<(String, String)> {
    let user = &value["authSessions"][API_HOST]["user"];
    let id = user["id"].as_str()?.trim();
    if id.is_empty() {
        return None;
    }
    let email = user["email"]
        .as_str()
        .unwrap_or("unknown email")
        .to_string();
    Some((id.to_string(), email))
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

struct Project {
    path: String,
    name: String,
    location: String,
    account: Option<String>,
}

fn read_projects(value: &serde_json::Value) -> Vec<Project> {
    let Some(map) = value["projects"].as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (path, raw) in map {
        let name = raw["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(path)
                    .to_string()
            });
        let location = raw["location"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("local")
            .to_string();
        let account = raw["accountId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        out.push(Project {
            path: path.clone(),
            name,
            location,
            account,
        });
    }
    out.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    out
}

fn owner_label(p: &Project, current: &str) -> String {
    match &p.account {
        None => "none".to_string(),
        Some(a) if a == current => "current".to_string(),
        Some(a) => format!("other ({})", short(a)),
    }
}

fn cmd_status(path: &Path) -> Result<(), String> {
    let (_, value) = load_state(path)?;
    let (cur_id, cur_email) = current_account(&value).ok_or_else(|| {
        "Freebuff Desktop is not signed in (no account in state.json)".to_string()
    })?;
    println!("Signed in : {cur_email} ({cur_id})");
    println!("State file: {}", path.display());
    println!();

    let projects = read_projects(&value);
    if projects.is_empty() {
        println!("No projects yet.");
        return Ok(());
    }
    let width = projects
        .iter()
        .map(|p| p.name.chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    println!("{:<width$}  {:<8}  OWNER", "NAME", "LOCATION");
    for p in &projects {
        println!(
            "{:<width$}  {:<8}  {}",
            p.name,
            p.location,
            owner_label(p, &cur_id)
        );
    }

    let local_other = projects
        .iter()
        .filter(|p| p.location == "local" && matches!(&p.account, Some(a) if a != &cur_id))
        .count();
    let cloud_other = projects
        .iter()
        .filter(|p| p.location != "local" && matches!(&p.account, Some(a) if a != &cur_id))
        .count();
    let unowned = projects
        .iter()
        .filter(|p| p.location == "local" && p.account.is_none())
        .count();
    println!();
    if local_other > 0 {
        println!(
            "{local_other} local project(s) belong to another account. Run 'fbacct claim --all' to move them to {cur_email}."
        );
    } else {
        println!("All local projects belong to {cur_email}.");
    }
    if cloud_other > 0 {
        println!("{cloud_other} cloud project(s) stay on their server account and are not moved.");
    }
    if unowned > 0 {
        println!(
            "{unowned} local project(s) have no owner yet; Freebuff Desktop claims them on open."
        );
    }
    Ok(())
}

fn cmd_accounts(path: &Path) -> Result<(), String> {
    let (_, value) = load_state(path)?;
    let (cur_id, cur_email) = current_account(&value).ok_or_else(|| {
        "Freebuff Desktop is not signed in (no account in state.json)".to_string()
    })?;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    counts.insert(cur_id.clone(), 0);
    for p in read_projects(&value) {
        if let Some(a) = p.account {
            *counts.entry(a).or_insert(0) += 1;
        }
    }
    let width = counts.keys().map(|k| k.len()).max().unwrap_or(7).max(7);
    println!("{:<width$}  {:>8}  NOTE", "ACCOUNT", "PROJECTS");
    for (account, count) in counts {
        let note = if account == cur_id {
            format!("signed in ({cur_email})")
        } else {
            String::new()
        };
        println!("{account:<width$}  {count:>8}  {note}");
    }
    Ok(())
}

struct ClaimOpts {
    all: bool,
    to: Option<String>,
    dry_run: bool,
    selectors: Vec<String>,
}

fn parse_claim(args: &[String]) -> Result<ClaimOpts, String> {
    let mut opts = ClaimOpts {
        all: false,
        to: None,
        dry_run: false,
        selectors: Vec::new(),
    };
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--all" | "-a" => opts.all = true,
            "--dry-run" | "-n" => opts.dry_run = true,
            "--to" | "-t" => {
                i += 1;
                let value = args
                    .get(i)
                    .ok_or_else(|| "--to needs an account ID".to_string())?;
                opts.to = Some(value.clone());
            }
            s if s.starts_with("--to=") => {
                let value = &s["--to=".len()..];
                if value.is_empty() {
                    return Err("--to needs an account ID".to_string());
                }
                opts.to = Some(value.to_string());
            }
            s if s.starts_with('-') => {
                return Err(format!("unknown option '{s}'. Run 'fbacct --help'."));
            }
            s => opts.selectors.push(s.to_string()),
        }
        i += 1;
    }
    if opts.all && !opts.selectors.is_empty() {
        return Err("use --all or project names, not both".to_string());
    }
    if !opts.all && opts.selectors.is_empty() {
        return Err("name at least one project, or use --all".to_string());
    }
    Ok(opts)
}

fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (i, b) in bytes.iter().enumerate() {
        let dash = matches!(i, 8 | 13 | 18 | 23);
        if dash {
            if *b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

fn resolve_account(value: &serde_json::Value, current: &str, spec: &str) -> Result<String, String> {
    let spec = spec.trim();
    if spec.eq_ignore_ascii_case("current") {
        return Ok(current.to_string());
    }
    let mut known: Vec<String> = vec![current.to_string()];
    for p in read_projects(value) {
        if let Some(a) = p.account
            && !known.iter().any(|k| k.eq_ignore_ascii_case(&a))
        {
            known.push(a);
        }
    }
    if let Some(found) = known.iter().find(|a| a.eq_ignore_ascii_case(spec)) {
        return Ok(found.clone());
    }
    if spec.len() >= 4 {
        let lower = spec.to_ascii_lowercase();
        let hits: Vec<&String> = known
            .iter()
            .filter(|a| a.to_ascii_lowercase().starts_with(&lower))
            .collect();
        if hits.len() == 1 {
            return Ok(hits[0].clone());
        }
        if hits.len() > 1 {
            return Err(format!(
                "account prefix '{spec}' matches {} accounts; use more characters",
                hits.len()
            ));
        }
    }
    if is_uuid(spec) {
        return Ok(spec.to_ascii_lowercase());
    }
    Err(format!(
        "unknown account '{spec}'. Run 'fbacct accounts' to see known IDs."
    ))
}

fn select_projects<'a>(
    projects: &'a [Project],
    selectors: &[String],
) -> Result<Vec<&'a Project>, String> {
    let mut out: Vec<&Project> = Vec::new();
    for sel in selectors {
        let trimmed = sel.trim_end_matches('/');
        let hits: Vec<&Project> = projects
            .iter()
            .filter(|p| {
                p.name.eq_ignore_ascii_case(trimmed)
                    || p.path == trimmed
                    || Path::new(&p.path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n == trimmed)
            })
            .collect();
        match hits.len() {
            1 => {
                if !out.iter().any(|p| p.path == hits[0].path) {
                    out.push(hits[0]);
                }
            }
            0 => return Err(format!("no project matches '{sel}'")),
            _ => {
                let list = hits
                    .iter()
                    .map(|p| format!("  {}  ({})", p.name, p.path))
                    .collect::<Vec<_>>()
                    .join("\n");
                return Err(format!(
                    "'{sel}' matches more than one project. Use the folder path:\n{list}"
                ));
            }
        }
    }
    Ok(out)
}

fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    path.with_file_name(format!("{name}.fbacct.bak"))
}

fn save_state(path: &Path, original: &str, value: &serde_json::Value) -> Result<(), String> {
    let backup = backup_path(path);
    fs::write(&backup, original)
        .map_err(|e| format!("cannot write backup {}: {e}", backup.display()))?;
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| format!("cannot encode state: {e}"))?
        + "\n";
    let tmp = path.with_file_name(format!(
        "{}.fbacct.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("state.json")
    ));
    let mut file = {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(&tmp)
            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?
    };
    file.write_all(text.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    drop(file);
    fs::rename(&tmp, path).map_err(|e| format!("cannot replace {}: {e}", path.display()))?;
    Ok(())
}

fn cmd_claim(path: &Path, args: &[String]) -> Result<(), String> {
    let opts = parse_claim(args)?;
    let (original, mut value) = load_state(path)?;
    let (cur_id, cur_email) = current_account(&value).ok_or_else(|| {
        "Freebuff Desktop is not signed in (no account in state.json)".to_string()
    })?;
    let target = match &opts.to {
        Some(spec) => resolve_account(&value, &cur_id, spec)?,
        None => cur_id.clone(),
    };
    let projects = read_projects(&value);

    let mut selected: Vec<&Project> = Vec::new();
    if opts.all {
        for p in &projects {
            if p.location != "local" {
                continue;
            }
            if matches!(&p.account, Some(a) if a != &target) {
                selected.push(p);
            }
        }
    } else {
        selected = select_projects(&projects, &opts.selectors)?;
        if let Some(p) = selected.iter().find(|p| p.location != "local") {
            return Err(format!(
                "'{}' is a cloud project. Cloud projects belong to their server account and cannot be moved.",
                p.name
            ));
        }
    }

    let changes: Vec<&&Project> = selected
        .iter()
        .filter(|p| p.account.as_deref() != Some(target.as_str()))
        .collect();
    if changes.is_empty() {
        if opts.all {
            println!("Nothing to change: every local project already belongs to {target}.");
        } else {
            println!("Nothing to change: already owned by {target}.");
        }
        return Ok(());
    }

    let width = changes
        .iter()
        .map(|p| p.name.chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    let target_label = if target == cur_id {
        format!("{target} ({cur_email})")
    } else {
        target.clone()
    };
    if opts.dry_run {
        for p in &changes {
            let from = p.account.as_deref().map(short).unwrap_or("none");
            println!(
                "would move  {:<width$}  {from} -> {}",
                p.name,
                short(&target)
            );
        }
        println!(
            "Dry run: {} project(s) would move to {target_label}. Nothing was written.",
            changes.len()
        );
        return Ok(());
    }

    for p in &changes {
        if let Some(entry) = value["projects"][&p.path].as_object_mut() {
            entry.insert(
                "accountId".to_string(),
                serde_json::Value::String(target.clone()),
            );
        }
    }
    save_state(path, &original, &value)?;
    for p in &changes {
        let from = p.account.as_deref().map(short).unwrap_or("none");
        println!("moved  {:<width$}  {from} -> {}", p.name, short(&target));
    }
    println!(
        "Moved {} project(s) to {target_label}. Backup: {}",
        changes.len(),
        backup_path(path).display()
    );
    if target == cur_id {
        println!("Open the folder in Freebuff Desktop now. No restart is needed.");
    }
    if !opts.all {
        let cloud_other = projects
            .iter()
            .filter(|p| p.location != "local" && matches!(&p.account, Some(a) if a != &target))
            .count();
        if cloud_other > 0 {
            println!("{cloud_other} cloud project(s) were not touched.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const CUR: &str = "ab18ed35-f991-4f32-9da8-d8941535b90d";
    const OLD: &str = "ea357225-e877-464b-8d75-7351eb1f3f4d";

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn fixture(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "fbacct-test-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let body = format!(
            r#"{{
  "uiPrefs": {{ "prompted": true }},
  "authSessions": {{
    "{API_HOST}": {{
      "token": "secret",
      "user": {{ "id": "{CUR}", "email": "bindles2@gmail.com", "name": "nick" }}
    }}
  }},
  "projects": {{
    "/p/old-local": {{ "id": "1", "name": "freebuff-xl", "location": "local", "apiHost": "{API_HOST}", "deviceCloud": true, "accountId": "{OLD}" }},
    "/p/cur-local": {{ "id": "2", "name": "misc", "location": "local", "apiHost": "{API_HOST}", "accountId": "{CUR}" }},
    "/p/none-local": {{ "id": "3", "name": "unowned", "location": "local" }},
    "/p/old-cloud": {{ "id": "4", "name": "deebuff", "location": "cloud", "apiHost": "{API_HOST}", "accountId": "{OLD}" }},
    "/p/dup-one": {{ "id": "5", "name": "dup", "location": "local", "accountId": "{OLD}" }},
    "/p/dup-two": {{ "id": "6", "name": "dup", "location": "local", "accountId": "{OLD}" }}
  }}
}}"#
        );
        fs::write(&path, body).unwrap();
        path
    }

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn acct(value: &serde_json::Value, path: &str) -> Option<String> {
        value["projects"][path]["accountId"]
            .as_str()
            .map(str::to_string)
    }

    #[test]
    fn claim_all_moves_only_local_projects_owned_by_others() {
        let path = fixture("all");
        cmd_claim(&path, &args(&["--all"])).unwrap();
        let (_, value) = load_state(&path).unwrap();
        assert_eq!(acct(&value, "/p/old-local").as_deref(), Some(CUR));
        assert_eq!(acct(&value, "/p/cur-local").as_deref(), Some(CUR));
        assert_eq!(acct(&value, "/p/none-local"), None);
        assert_eq!(acct(&value, "/p/old-cloud").as_deref(), Some(OLD));
        // Other fields are kept.
        assert_eq!(value["projects"]["/p/old-local"]["name"], "freebuff-xl");
        assert_eq!(value["projects"]["/p/old-local"]["deviceCloud"], true);
        assert_eq!(value["uiPrefs"]["prompted"], true);
        // Backup holds the original file.
        let backup = fs::read_to_string(backup_path(&path)).unwrap();
        let backup_json: serde_json::Value = serde_json::from_str(&backup).unwrap();
        assert_eq!(acct(&backup_json, "/p/old-local").as_deref(), Some(OLD));
    }

    #[test]
    fn claim_named_project_moves_one() {
        let path = fixture("named");
        cmd_claim(&path, &args(&["freebuff-xl"])).unwrap();
        let (_, value) = load_state(&path).unwrap();
        assert_eq!(acct(&value, "/p/old-local").as_deref(), Some(CUR));
        assert_eq!(acct(&value, "/p/dup-one").as_deref(), Some(OLD));
    }

    #[test]
    fn claim_by_folder_path_and_basename() {
        let path = fixture("path");
        cmd_claim(&path, &args(&["old-local"])).unwrap();
        let (_, value) = load_state(&path).unwrap();
        assert_eq!(acct(&value, "/p/old-local").as_deref(), Some(CUR));

        cmd_claim(&path, &args(&["/p/dup-one"])).unwrap();
        let (_, value) = load_state(&path).unwrap();
        assert_eq!(acct(&value, "/p/dup-one").as_deref(), Some(CUR));
        assert_eq!(acct(&value, "/p/dup-two").as_deref(), Some(OLD));
    }

    #[test]
    fn claim_to_other_account_by_prefix() {
        let path = fixture("to");
        cmd_claim(&path, &args(&["misc", "--to", "ea357225"])).unwrap();
        let (_, value) = load_state(&path).unwrap();
        assert_eq!(acct(&value, "/p/cur-local").as_deref(), Some(OLD));
    }

    #[test]
    fn claim_dry_run_writes_nothing() {
        let path = fixture("dry");
        let before = fs::read_to_string(&path).unwrap();
        cmd_claim(&path, &args(&["--all", "--dry-run"])).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(!backup_path(&path).exists());
    }

    #[test]
    fn claim_refuses_cloud_project() {
        let path = fixture("cloud");
        let err = cmd_claim(&path, &args(&["deebuff"])).unwrap_err();
        assert!(err.contains("cloud project"), "{err}");
    }

    #[test]
    fn claim_reports_unknown_and_ambiguous_projects() {
        let path = fixture("ambig");
        let err = cmd_claim(&path, &args(&["nope"])).unwrap_err();
        assert!(err.contains("no project matches"), "{err}");
        let err = cmd_claim(&path, &args(&["dup"])).unwrap_err();
        assert!(err.contains("more than one"), "{err}");
    }

    #[test]
    fn claim_rejects_bad_options() {
        let path = fixture("opts");
        assert!(parse_claim(&args(&[])).is_err());
        assert!(parse_claim(&args(&["--all", "misc"])).is_err());
        assert!(parse_claim(&args(&["--bogus"])).is_err());
        assert!(parse_claim(&args(&["misc", "--to"])).is_err());
        let err = cmd_claim(&path, &args(&["--all", "--to", "not-an-account"])).unwrap_err();
        assert!(err.contains("unknown account"), "{err}");
    }

    #[test]
    fn resolve_account_rules() {
        let (_, value) = load_state(&fixture("resolve")).unwrap();
        assert_eq!(resolve_account(&value, CUR, "current").unwrap(), CUR);
        assert_eq!(resolve_account(&value, CUR, &OLD[..8]).unwrap(), OLD);
        // Unknown full UUIDs are accepted for accounts not seen yet.
        let fresh = "12345678-1234-1234-1234-123456789abc";
        assert_eq!(resolve_account(&value, CUR, fresh).unwrap(), fresh);
        assert!(resolve_account(&value, CUR, "zzz").is_err());
        assert!(resolve_account(&value, CUR, "12345678-1234").is_err());
    }

    #[test]
    fn status_reads_without_writing() {
        let path = fixture("status");
        let before = fs::read_to_string(&path).unwrap();
        cmd_status(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(!backup_path(&path).exists());
    }
}
