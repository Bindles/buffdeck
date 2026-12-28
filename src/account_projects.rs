//! Which Freebuff account owns which project, grouped by PC.
//!
//! The owner comes from the `accountId` on each project in Freebuff Desktop's
//! own `state.json` on each PC (read-only). Peer projects arrive through the
//! BuffDeck workspace index, which now carries the same `account_id` and a
//! label. Display names come from local account logins (`credentials.json`)
//! and signed-in desktop accounts; an account with no local name is shown by
//! its short ID. No vendor file is changed and no secret is printed.

use crate::desktop::DesktopData;
use crate::project_index::WorkspaceIndex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

/// How often the FLEET card rebuilds the view (milliseconds).
pub const REFRESH_MS: i64 = 8_000;

/// One project row: folder name, full path and the PC it lives on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountProjectItem {
    pub pc: String,
    pub name: String,
    pub path: String,
    pub remote: bool,
}

/// One Freebuff account and all its projects across the fleet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountGroup {
    pub account_id: String,
    pub label: String,
    pub projects: Vec<AccountProjectItem>,
}

/// Full view model for the FLEET accounts card and `buffdeck-msg accounts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountProjectsView {
    pub groups: Vec<AccountGroup>,
    pub generated_ms: i64,
}

/// First 8 characters of an account ID (enough to tell accounts apart).
pub fn short_id(id: &str) -> String {
    id.trim().chars().take(8).collect()
}

/// Plain name for an account with no known email: `Account ab18ed35`.
pub fn fallback_label(id: &str) -> String {
    let short = short_id(id);
    if short.is_empty() {
        "Account".to_string()
    } else {
        format!("Account {short}")
    }
}

/// Read `(account id, display label)` from one Freebuff `credentials.json`
/// file. Only `id`, `email` and `name` are used; tokens are never read out.
pub fn read_credential_label(path: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let obj = value.as_object()?;
    let rec = obj
        .get("default")
        .filter(|v| v.is_object())
        .or_else(|| obj.values().find(|v| v.is_object()))?;
    let id = rec.get("id")?.as_str()?.trim();
    if id.is_empty() {
        return None;
    }
    let email = rec
        .get("email")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let name = rec
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let label = if !email.is_empty() { email } else { name };
    if label.is_empty() {
        return None;
    }
    Some((id.to_string(), label.to_string()))
}

/// Account labels known from BuffDeck's account slots and held logins.
pub fn credential_labels() -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    for slot in 0..crate::config::MAX_PROFILES {
        let live = crate::config::profile_config_dir(slot).join("credentials.json");
        if let Some((id, label)) = read_credential_label(&live) {
            out.entry(id).or_insert(label);
        }
        let held = crate::config::held_credentials_path(slot);
        if let Some((id, label)) = read_credential_label(&held) {
            out.entry(id).or_insert(label);
        }
    }
    out
}

/// Credential labels plus the accounts currently signed in to Freebuff Desktop.
pub fn labels_with_desktop(desktop: &DesktopData) -> HashMap<String, String> {
    let mut out = credential_labels();
    for (id, email) in &desktop.auth_accounts {
        let id = id.trim();
        let email = email.trim();
        if !id.is_empty() && !email.is_empty() {
            out.entry(id.to_string())
                .or_insert_with(|| email.to_string());
        }
    }
    out
}

fn base_name(path: &str) -> String {
    Path::new(path.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("(unnamed project)")
        .to_string()
}

/// Group one workspace index (this PC plus cached peers) by owning account.
/// Projects with no `account_id` are not Freebuff-owned and are left out.
pub fn group_projects(
    index: &WorkspaceIndex,
    labels: &HashMap<String, String>,
) -> Vec<AccountGroup> {
    let mut groups: BTreeMap<String, AccountGroup> = BTreeMap::new();
    for p in &index.projects {
        let id = p.account_id.trim();
        if id.is_empty() {
            continue;
        }
        let label = labels
            .get(id)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .or_else(|| Some(p.account_label.trim()).filter(|s| !s.is_empty()))
            .map(str::to_string)
            .unwrap_or_else(|| fallback_label(id));
        let name = if p.name.trim().is_empty() {
            base_name(&p.path)
        } else {
            p.name.trim().to_string()
        };
        let group = groups
            .entry(id.to_string())
            .or_insert_with(|| AccountGroup {
                account_id: id.to_string(),
                label: label.clone(),
                projects: Vec::new(),
            });
        // A real name beats the short-ID fallback when another row has one.
        if group.label == fallback_label(id) && label != group.label {
            group.label = label;
        }
        group.projects.push(AccountProjectItem {
            pc: p.pc.trim().to_string(),
            name,
            path: p.path.trim().to_string(),
            remote: p.remote,
        });
    }
    let mut out: Vec<AccountGroup> = groups.into_values().collect();
    for g in &mut out {
        g.projects.sort_by(|a, b| {
            a.pc.to_ascii_lowercase()
                .cmp(&b.pc.to_ascii_lowercase())
                .then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
                .then_with(|| a.path.cmp(&b.path))
        });
    }
    out.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
            .then_with(|| a.account_id.cmp(&b.account_id))
    });
    out
}

/// Build the view for the live fleet: this PC's workspace index plus cached
/// peer indexes, grouped by Freebuff account.
pub fn load_view(now_ms: i64) -> AccountProjectsView {
    let index = crate::workspace_sync::merged_index(now_ms);
    let labels = credential_labels();
    AccountProjectsView {
        groups: group_projects(&index, &labels),
        generated_ms: now_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project_index::ProjectEntry;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_file(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-account-projects-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("credentials.json")
    }

    fn entry(name: &str, path: &str, pc: &str, account: &str, label: &str) -> ProjectEntry {
        ProjectEntry {
            name: name.into(),
            path: path.into(),
            pc: pc.into(),
            account_id: account.into(),
            account_label: label.into(),
            ..Default::default()
        }
    }

    #[test]
    fn credential_label_prefers_email_and_never_needs_tokens() {
        let path = temp_file("cred");
        fs::write(
            &path,
            r#"{"default":{"id":"11111111-2222-3333-4444-555555555555","name":"Alex","email":"alex@example.com","token":"secret-value"}}"#,
        )
        .unwrap();
        let got = read_credential_label(&path).unwrap();
        assert_eq!(got.0, "11111111-2222-3333-4444-555555555555");
        assert_eq!(got.1, "alex@example.com");
        // A missing or broken file returns nothing.
        assert!(read_credential_label(&path.with_file_name("nope.json")).is_none());
        fs::write(&path, "{broken").unwrap();
        assert!(read_credential_label(&path).is_none());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn groups_by_account_across_pcs_with_short_id_fallback() {
        let index = WorkspaceIndex {
            projects: vec![
                entry("zeta", "C:\\p\\zeta", "ASUS", "acc-a", "alex@example.com"),
                entry("alpha", "C:\\p\\alpha", "ASUS", "acc-a", ""),
                entry("legion-one", "/home/x/one", "Legion", "acc-a", ""),
                entry("mystery", "C:\\p\\m", "ASUS", "2eff3678-aaaa", ""),
                entry("not-freebuff", "C:\\p\\plain", "ASUS", "", ""),
            ],
            ..Default::default()
        };
        let mut labels = HashMap::new();
        labels.insert("acc-a".to_string(), "alex@example.com".to_string());
        let groups = group_projects(&index, &labels);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].account_id, "2eff3678-aaaa");
        assert_eq!(groups[0].label, "Account 2eff3678");
        assert_eq!(groups[0].projects.len(), 1);
        assert_eq!(groups[1].label, "alex@example.com");
        let names: Vec<&str> = groups[1].projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "zeta", "legion-one"]);
        assert!(!groups[1].projects[2].remote);
        // No Freebuff account means no row in this view.
        assert!(
            groups
                .iter()
                .all(|g| g.projects.iter().all(|p| p.name != "not-freebuff"))
        );
    }

    #[test]
    fn desktop_labels_fill_missing_credential_names() {
        let desktop = DesktopData {
            auth_accounts: vec![("acc-b".into(), "bindlez@example.com".into())],
            ..Default::default()
        };
        let labels = labels_with_desktop(&desktop);
        assert_eq!(
            labels.get("acc-b").map(String::as_str),
            Some("bindlez@example.com")
        );
    }
}
