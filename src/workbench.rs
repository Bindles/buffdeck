//! Pure WORKBENCH grouping model: grouped project sidebar, provider rows, and
//! the Chat/Code switch. No UI; the only file read is `<project>/.git/HEAD` for
//! the sidebar project details. Easy to test and to reuse in Astra 6.3.

#[cfg(test)]
use crate::providers::{ProviderId, ProviderSlot, SlotRole};
use crate::util::one_line;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WbView {
    Chat,
    Code,
}

impl WbView {
    #[allow(dead_code)]
    pub fn toggle(self) -> Self {
        match self {
            WbView::Chat => WbView::Code,
            WbView::Code => WbView::Chat,
        }
    }
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            WbView::Chat => "Chat",
            WbView::Code => "Code",
        }
    }
}

/// One project group in the left sidebar. Sessions (chat tabs, code folders,
/// provider runs) are grouped under the project they belong to and split into
/// Working (live/working now) and Settled (idle or ended) lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WbGroup {
    pub name: String,
    pub path: String,
    /// Sessions that are alive and working in this project.
    pub working: Vec<String>,
    /// Sessions that are idle, waiting, or ended in this project.
    pub settled: Vec<String>,
}

impl WbGroup {
    /// Total sessions in this project (working + settled).
    pub fn total(&self) -> usize {
        self.working.len() + self.settled.len()
    }

    /// Case-insensitive sidebar search across project name, path, and both
    /// session lists.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        self.name.to_ascii_lowercase().contains(&q)
            || self.path.to_ascii_lowercase().contains(&q)
            || self
                .working
                .iter()
                .chain(self.settled.iter())
                .any(|i| i.to_ascii_lowercase().contains(&q))
    }
}

fn push_session(
    working: &mut Vec<String>,
    settled: &mut Vec<String>,
    label: String,
    is_working: bool,
) {
    let label = label.trim().to_string();
    if label.is_empty() {
        return;
    }
    if is_working {
        settled.retain(|x| x != &label);
        if !working.contains(&label) {
            working.push(label);
        }
    } else if !working.contains(&label) && !settled.contains(&label) {
        settled.push(label);
    }
}

/// Build project groups from named inputs. Duplicate names merge and keep the
/// first non-empty path. Each item is `(label, working)`. Order is preserved:
/// the caller puts the active project first, then the most recent ones.
pub fn group_projects(
    entries: &[(String, String, Vec<(String, bool)>)],
    max_groups: usize,
) -> Vec<WbGroup> {
    let cap = max_groups.max(1);
    let mut out: Vec<WbGroup> = Vec::new();
    for (name, path, items) in entries {
        let name = name.trim();
        let display = if name.is_empty() {
            let folder = path
                .trim()
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("");
            if folder.is_empty() {
                "Unfiled".to_string()
            } else {
                folder.to_string()
            }
        } else {
            name.to_string()
        };
        if let Some(g) = out.iter_mut().find(|g| g.name == display) {
            if g.path.trim().is_empty() && !path.trim().is_empty() {
                g.path = path.trim().to_string();
            }
            for (it, working) in items {
                push_session(&mut g.working, &mut g.settled, it.clone(), *working);
            }
        } else if out.len() < cap {
            let mut working = Vec::new();
            let mut settled = Vec::new();
            for (it, is_working) in items {
                push_session(&mut working, &mut settled, it.clone(), *is_working);
            }
            out.push(WbGroup {
                name: display,
                path: path.trim().to_string(),
                working,
                settled,
            });
        }
    }
    out
}

/// One compact provider row at the bottom of the WORKBENCH sidebar. Freebuff
/// is shown as the human-started CLI; Desktop stays a monitor row; off slots
/// are dimmed but never hidden, so the 8-slot map is always obvious.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg(test)]
pub struct ProviderRow {
    pub index: usize,
    pub provider: ProviderId,
    pub alias: &'static str,
    pub label: String,
    pub role: SlotRole,
    pub state: &'static str,
    pub active: bool,
    pub warning: Option<String>,
}

#[cfg(test)]
pub fn provider_rows(slots: &[ProviderSlot], active: Option<usize>) -> Vec<ProviderRow> {
    slots
        .iter()
        .take(crate::providers::MAX_SLOTS)
        .enumerate()
        .map(|(i, s)| {
            let state = match s.provider {
                ProviderId::FreebuffCli => {
                    if s.enabled {
                        "CLI · you start it"
                    } else {
                        "off"
                    }
                }
                ProviderId::FreebuffDesktop => "read-only monitor",
                ProviderId::Reserved => "reserved",
                _ if !s.enabled => "off",
                _ => "ready",
            };
            let warning = match s.provider {
                ProviderId::FreebuffCli => Some(crate::providers::FAIR_USE_WARNING.to_string()),
                ProviderId::FreebuffDesktop => {
                    Some(crate::providers::SIMULTANEOUS_WARNING.to_string())
                }
                _ => None,
            };
            ProviderRow {
                index: i,
                provider: s.provider,
                alias: s.provider.alias(),
                label: s.label.clone(),
                role: s.role,
                state,
                active: active == Some(i),
                warning,
            }
        })
        .collect()
}

/// Compact one-line summary for the status strip: enabled non-Freebuff
/// providers, e.g. "Kilo · OpenCode · Junie". Never lists credentials or
/// accounts.
#[cfg(test)]
pub fn ready_summary(slots: &[ProviderSlot]) -> String {
    let names: Vec<String> = slots
        .iter()
        .filter(|s| s.enabled && !s.provider.is_freebuff() && s.provider != ProviderId::Reserved)
        .map(|s| s.label.clone())
        .collect();
    if names.is_empty() {
        "No non-Freebuff provider is on. Open CONFIG → ACCOUNTS to enable one.".to_string()
    } else {
        names.join(" · ")
    }
}

/// Freebuff fairness check before any sign-in or launch: two Desktop accounts
/// block Freebuff; an unacknowledged warning blocks all Freebuff slots.
pub fn freebuff_gate(ack: bool, desktop_signed: usize) -> Result<(), String> {
    if desktop_signed > crate::providers::MAX_FREEBUFF_DESKTOP {
        return Err(crate::providers::TWO_DESKTOP_WARNING.to_string());
    }
    if !ack {
        return Err(crate::providers::FAIR_USE_WARNING.to_string());
    }
    Ok(())
}

/// Extra details shown for one project folder in the WORKBENCH sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectDetails {
    /// Current git branch (or `detached <hash>` / `no git`).
    pub branch: String,
    /// Compact age of the last folder change (`now`, `5m`, `2h`, `3d`).
    pub age: String,
    /// Machine name shown for the project (never a secret).
    pub computer: String,
}

impl ProjectDetails {
    /// One compact line: `branch · age · computer` (empty parts are skipped).
    pub fn line(&self) -> String {
        [self.branch.trim(), self.age.trim(), self.computer.trim()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Parse the contents of a git `HEAD` file without running git:
/// `ref: refs/heads/<branch>` gives `<branch>`, a hex object id gives
/// `detached <first 7>`, and anything else gives `no git`.
pub fn parse_git_head(head: &str) -> String {
    let h = head.trim();
    if h.is_empty() {
        return "no git".into();
    }
    if let Some(r) = h.strip_prefix("ref:") {
        let r = r.trim();
        let name = r.strip_prefix("refs/heads/").unwrap_or(r);
        if name.is_empty() {
            return "no git".into();
        }
        return one_line(name, 28);
    }
    if h.len() >= 7 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("detached {}", &h[..7]);
    }
    "no git".into()
}

/// Git branch for a project folder, read from `<path>/.git/HEAD`. A `.git`
/// file with `gitdir: <dir>` is followed, as in linked worktrees. Never runs
/// git. Returns `no git` when the folder is not a git working tree.
pub fn git_branch(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return "no git".into();
    }
    let root = std::path::Path::new(trimmed);
    let dotgit = root.join(".git");
    let git_dir = if dotgit.is_dir() {
        dotgit
    } else if dotgit.is_file() {
        let Ok(txt) = std::fs::read_to_string(&dotgit) else {
            return "no git".into();
        };
        let Some(rest) = txt.trim().strip_prefix("gitdir:") else {
            return "no git".into();
        };
        let dir = std::path::Path::new(rest.trim());
        if dir.is_absolute() {
            dir.to_path_buf()
        } else {
            root.join(dir)
        }
    } else {
        return "no git".into();
    };
    match std::fs::read_to_string(git_dir.join("HEAD")) {
        Ok(head) => parse_git_head(&head),
        Err(_) => "no git".into(),
    }
}

/// Compact age for a folder timestamp: `now`, `Nm`, `Nh`, `Nd`; empty when
/// the timestamp is unknown or the clock is ahead of `now_ms`.
pub fn compact_age(modified_ms: i64, now_ms: i64) -> String {
    if modified_ms <= 0 || now_ms <= 0 {
        return String::new();
    }
    let secs = ((now_ms - modified_ms) / 1000).max(0);
    if secs < 60 {
        "now".into()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

/// Sidebar details for one project folder (`branch · age · computer`).
/// `computer` falls back to `this PC` when the machine name is empty.
pub fn project_details(
    path: &str,
    modified_ms: i64,
    now_ms: i64,
    computer: &str,
) -> ProjectDetails {
    let pc = computer.trim();
    ProjectDetails {
        branch: git_branch(path),
        age: compact_age(modified_ms, now_ms),
        computer: if pc.is_empty() {
            "this PC".into()
        } else {
            one_line(pc, 18)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::default_slots;

    #[test]
    fn groups_merge_duplicates_split_working_and_settled_and_use_folder_when_unnamed() {
        let entries = vec![
            ("".into(), "/home/me/app".into(), vec![("a1".into(), false)]),
            (
                "BuffDeck".into(),
                "/src/buffdeck".into(),
                vec![("a2".into(), false)],
            ),
            (
                "BuffDeck".into(),
                "".into(),
                vec![
                    ("Kilo".into(), true),
                    ("a2".into(), false),
                    ("Kilo".into(), false),
                    ("Antigravity".into(), true),
                ],
            ),
        ];
        let g = group_projects(&entries, 12);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].name, "app");
        assert_eq!(g[0].settled, vec!["a1".to_string()]);
        assert!(g[0].working.is_empty());
        assert_eq!(g[1].name, "BuffDeck");
        assert_eq!(
            g[1].working,
            vec!["Kilo".to_string(), "Antigravity".to_string()]
        );
        assert_eq!(g[1].settled, vec!["a2".to_string()]);
        assert_eq!(g[1].total(), 3);
        assert_eq!(g[1].path, "/src/buffdeck");
        assert!(g[1].matches("kilo"));
        assert!(g[1].matches("BUFFDECK"));
        assert!(g[1].matches("src/buff"));
        assert!(!g[1].matches("unrelated"));
        assert!(g[1].matches("  "));
        // Cap keeps the first groups.
        assert_eq!(group_projects(&entries, 1).len(), 1);
    }

    #[test]
    fn provider_rows_cover_all_eight_slots_with_compact_states() {
        let slots = default_slots();
        let rows = provider_rows(&slots, Some(3));
        assert_eq!(rows.len(), 8);
        assert!(rows[3].active);
        assert_eq!(rows[0].alias, "freebuff");
        assert!(rows[0].state.contains("you start it"));
        assert_eq!(rows[1].state, "read-only monitor");
        assert_eq!(rows[7].state, "reserved");
        assert!(rows[6].warning.is_none());
    }

    #[test]
    fn freebuff_gate_blocks_two_desktop_and_unacked_terms() {
        assert!(
            freebuff_gate(false, 0)
                .unwrap_err()
                .contains("one Freebuff CLI")
        );
        assert!(freebuff_gate(true, 2).unwrap_err().contains("CAP EXCEEDED"));
        assert!(freebuff_gate(true, 1).is_ok());
        assert!(freebuff_gate(true, 0).is_ok());
    }

    #[test]
    fn ready_summary_is_compact_and_never_lists_secrets() {
        let mut slots = default_slots();
        assert!(ready_summary(&slots).contains("No non-Freebuff provider is on"));
        slots[2].enabled = true;
        slots[3].enabled = true;
        let s = ready_summary(&slots);
        assert!(s.contains("OpenCode"));
        assert!(s.contains("Kilo"));
        assert!(!s.contains("Freebuff"));
        let off: Vec<_> = slots
            .into_iter()
            .map(|mut s| {
                s.enabled = false;
                s
            })
            .collect();
        assert!(ready_summary(&off).contains("No non-Freebuff provider is on"));
        assert_eq!(WbView::Chat.toggle(), WbView::Code);
        assert_eq!(WbView::Code.toggle(), WbView::Chat);
    }

    #[test]
    fn project_details_parse_git_head_age_and_computer() {
        assert_eq!(parse_git_head("ref: refs/heads/main\n"), "main");
        assert_eq!(
            parse_git_head("ref: refs/heads/feature/sidebar\n"),
            "feature/sidebar"
        );
        assert_eq!(
            parse_git_head("0123456789abcdef0123456789abcdef01234567\n"),
            "detached 0123456"
        );
        assert_eq!(parse_git_head("  "), "no git");
        assert_eq!(parse_git_head("garbage"), "no git");
        assert_eq!(compact_age(0, 10_000), "");
        assert_eq!(compact_age(1_000_000, 1_030_000), "now");
        assert_eq!(compact_age(1_000_000, 1_000_000 + 5 * 60_000), "5m");
        assert_eq!(compact_age(1_000_000, 1_000_000 + 2 * 3_600_000), "2h");
        assert_eq!(compact_age(1_000_000, 1_000_000 + 3 * 86_400_000), "3d");
        let d = project_details("", 1_000_000, 1_000_000 + 3_600_000, "RIG");
        assert_eq!(d.branch, "no git");
        assert_eq!(d.age, "1h");
        assert_eq!(d.computer, "RIG");
        assert_eq!(d.line(), "no git · 1h · RIG");
        let d = project_details("", 0, 0, "  ");
        assert_eq!(d.age, "");
        assert_eq!(d.computer, "this PC");
        assert_eq!(d.line(), "no git · this PC");
    }

    #[test]
    fn project_details_read_git_head_from_folder_and_worktree_file() {
        let base = std::env::temp_dir().join(format!(
            "bd_wb_details_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/release/v1\n").unwrap();
        let d = project_details(
            repo.to_str().unwrap(),
            1_000_000,
            1_000_000 + 2 * 86_400_000,
            "WB-PC",
        );
        assert_eq!(d.branch, "release/v1");
        assert_eq!(d.age, "2d");
        assert_eq!(d.computer, "WB-PC");
        assert_eq!(d.line(), "release/v1 · 2d · WB-PC");
        // Linked worktree: `.git` is a file that points at the worktree git dir.
        let wt = base.join("wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(base.join("main-git/worktrees/wt")).unwrap();
        std::fs::write(
            base.join("main-git/worktrees/wt/HEAD"),
            "ref: refs/heads/wt-branch\n",
        )
        .unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../main-git/worktrees/wt\n").unwrap();
        assert_eq!(git_branch(wt.to_str().unwrap()), "wt-branch");
        // Detached HEAD and a plain folder without git.
        std::fs::write(
            repo.join(".git/HEAD"),
            "abcdef1234567890abcdef1234567890abcdef12\n",
        )
        .unwrap();
        assert_eq!(git_branch(repo.to_str().unwrap()), "detached abcdef1");
        let plain = base.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert_eq!(git_branch(plain.to_str().unwrap()), "no git");
        let _ = std::fs::remove_dir_all(&base);
    }
}
