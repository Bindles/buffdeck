//! Pure WORKBENCH grouping model: grouped project sidebar, provider rows, and
//! the Chat/Code switch. No UI; the only file read is `<project>/.git/HEAD` for
//! the sidebar project details. Easy to test and to reuse in Astra 6.3.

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

/// One project input for `group_projects`: `(name, path, [(label, working)])`.
pub type WbGroupInput = (String, String, Vec<(String, bool)>);

/// Build project groups from named inputs. Duplicate names merge and keep the
/// first non-empty path. Each item is `(label, working)`. Order is preserved:
/// the caller puts the active project first, then the most recent ones.
pub fn group_projects(entries: &[WbGroupInput], max_groups: usize) -> Vec<WbGroup> {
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

/// Longest hover-card title kept (characters).
pub const HOVER_TITLE_MAX: usize = 96;
/// Longest hover-card path/subtitle kept (characters).
pub const HOVER_SUB_MAX: usize = 140;
/// Longest hover-card detail line kept (characters).
pub const HOVER_LINE_MAX: usize = 160;

/// Content of the WORKBENCH sidebar hover card for the row under the pointer.
/// All text is one-line, trimmed, and bounded so a long path or label cannot
/// overflow the narrow sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoverCard {
    /// `project`, `working`, `settled`, or `provider`.
    pub kind: &'static str,
    pub title: String,
    pub subtitle: String,
    pub lines: Vec<String>,
}

impl HoverCard {
    /// One-line log summary: `kind · title` capped at 80 characters.
    pub fn log_summary(&self) -> String {
        format!("{} · {}", self.kind, one_line(&self.title, 80))
    }
}

/// Stable identity for one sidebar group: its path when present, otherwise its
/// display name. Used to match hover state across list refreshes and search.
pub fn project_identity(group: &WbGroup) -> String {
    let path = group.path.trim();
    if path.is_empty() {
        format!("name:{}", group.name.trim())
    } else {
        path.to_string()
    }
}

pub fn project_hover_key(group: &WbGroup) -> String {
    format!("project:{}", project_identity(group))
}

pub fn session_hover_key(group: &WbGroup, label: &str, working: bool) -> String {
    format!(
        "{}:{}:{}",
        if working { "working" } else { "settled" },
        project_identity(group),
        label.trim()
    )
}

fn folder_from_path(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['/', '\\']);
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed).trim();
    if name.is_empty() {
        "Unfiled".to_string()
    } else {
        name.to_string()
    }
}

fn details_hover_line(details: Option<&ProjectDetails>) -> Option<String> {
    let line = one_line(&details?.line(), HOVER_LINE_MAX);
    (!line.is_empty()).then_some(line)
}

/// Hover card for a project row: full name, full path, W/S counts, and the
/// cached project details line when available. Returns None for an empty group.
pub fn project_hover_card(group: &WbGroup, details: Option<&ProjectDetails>) -> Option<HoverCard> {
    let name = group.name.trim();
    let path = group.path.trim();
    if name.is_empty() && path.is_empty() {
        return None;
    }
    let title = if name.is_empty() {
        folder_from_path(path)
    } else {
        name.to_string()
    };
    let subtitle = if path.is_empty() {
        "No folder path".to_string()
    } else {
        one_line(path, HOVER_SUB_MAX)
    };
    let mut lines = vec![format!(
        "W {} · S {}",
        group.working.len(),
        group.settled.len()
    )];
    if let Some(line) = details_hover_line(details) {
        lines.push(line);
    }
    Some(HoverCard {
        kind: "project",
        title: one_line(&title, HOVER_TITLE_MAX),
        subtitle,
        lines,
    })
}

/// Hover card for a WORKING or SETTLED session row: the full row label (not the
/// 25-character row clip), project name and path, status, counts, and details.
pub fn session_hover_card(
    group: &WbGroup,
    label: &str,
    working: bool,
    details: Option<&ProjectDetails>,
) -> Option<HoverCard> {
    let label = label.trim();
    if label.is_empty() {
        return None;
    }
    let name = group.name.trim();
    let path = group.path.trim();
    let project = match (name.is_empty(), path.is_empty()) {
        (false, false) => format!("{} · {}", name, path),
        (false, true) => name.to_string(),
        (true, false) => folder_from_path(path),
        (true, true) => "Unfiled".to_string(),
    };
    let (kind, status) = if working {
        ("working", "WORKING")
    } else {
        ("settled", "SETTLED")
    };
    let mut lines = vec![
        format!("STATUS · {}", status),
        format!("W {} · S {}", group.working.len(), group.settled.len()),
    ];
    if let Some(line) = details_hover_line(details) {
        lines.push(line);
    }
    Some(HoverCard {
        kind,
        title: one_line(label, HOVER_TITLE_MAX),
        subtitle: one_line(&project, HOVER_SUB_MAX),
        lines,
    })
}

/// Stable identity for one PROVIDERS row in the WORKBENCH sidebar.
pub fn provider_hover_key(idx: usize) -> String {
    format!("provider:{}", idx)
}

fn slot_role_label(role: SlotRole) -> &'static str {
    match role {
        SlotRole::Heavy => "HEAVY",
        SlotRole::Support => "SUPPORT",
        SlotRole::Monitor => "MONITOR",
    }
}

/// What a provider can do in BuffDeck's own bridges, as one hover-card line.
fn provider_caps_line(caps: crate::providers::ProviderCaps) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if caps.native_tool_loop {
        parts.push("native tool loop");
    }
    if caps.computer_use {
        parts.push("computer-use (opt-in, default off)");
    }
    if caps.interactive_only {
        parts.push("interactive only");
    }
    if caps.freebuff {
        parts.push("human-started only");
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("CAPS · {}", parts.join(" · "))
    }
}

/// Hover card for a PROVIDERS row in the wide WORKBENCH sidebar: the full
/// label (the row clips it at 14 characters), provider alias and slot index,
/// state, role, model hint, and what the provider can do in BuffDeck's own
/// bridges. Returns None for the Reserved slot, which never gets a row.
pub fn provider_hover_card(idx: usize, slot: &ProviderSlot, state: &str) -> Option<HoverCard> {
    if slot.provider == ProviderId::Reserved {
        return None;
    }
    let label = if slot.label.trim().is_empty() {
        slot.provider.alias()
    } else {
        slot.label.trim()
    };
    let state = state.trim();
    let state = if state.is_empty() { "off" } else { state };
    let mut lines = vec![
        format!(
            "STATUS · {}",
            one_line(state, HOVER_LINE_MAX).to_ascii_uppercase()
        ),
        format!("ROLE · {}", slot_role_label(slot.role)),
    ];
    let pref = slot.model_preference.trim();
    if !pref.is_empty() {
        lines.push(one_line(&format!("MODEL · {}", pref), HOVER_LINE_MAX));
    }
    let caps = provider_caps_line(crate::providers::capabilities(slot.provider));
    if !caps.is_empty() {
        lines.push(caps);
    }
    Some(HoverCard {
        kind: "provider",
        title: one_line(label, HOVER_TITLE_MAX),
        subtitle: one_line(
            &format!("{} · slot {}", slot.provider.alias(), idx),
            HOVER_SUB_MAX,
        ),
        lines,
    })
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

/// Worktree and branch badge for a recent project row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectBadge {
    /// True for a linked git worktree (`.git` is a file with `gitdir:`).
    pub is_worktree: bool,
    /// Branch read from `HEAD` (`no git` when the folder is not a repo).
    pub branch: String,
    /// Short label shown on the row (`WT` for a linked worktree).
    pub label: String,
}

/// True when `<path>/.git` is a file pointing at a linked git worktree admin
/// dir (which has a `commondir` file), not a normal `.git` directory and not a
/// submodule (`gitdir: .../.git/modules/<name>` also has a `commondir`-less
/// gitdir).
pub fn is_linked_worktree(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let root = std::path::Path::new(trimmed);
    let dotgit = root.join(".git");
    match std::fs::metadata(&dotgit) {
        Ok(m) if m.is_file() => {
            let Ok(txt) = std::fs::read_to_string(&dotgit) else {
                return false;
            };
            let Some(rest) = txt.trim_start().strip_prefix("gitdir:") else {
                return false;
            };
            let dir = std::path::Path::new(rest.trim());
            let admin = if dir.is_absolute() {
                dir.to_path_buf()
            } else {
                root.join(dir)
            };
            admin.join("commondir").is_file()
        }
        _ => false,
    }
}

/// Worktree flag, branch, and short label for one project folder.
pub fn project_badge(path: &str) -> ProjectBadge {
    let is_worktree = is_linked_worktree(path);
    ProjectBadge {
        is_worktree,
        branch: git_branch(path),
        label: if is_worktree {
            "WT".into()
        } else {
            String::new()
        },
    }
}

/// One recent project folder shown on the DECK launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentProject {
    /// Folder path (canonical when possible, otherwise the trimmed path).
    pub path: String,
    /// Last path component, used as the display name.
    pub name: String,
    /// Worktree and branch badge.
    pub badge: ProjectBadge,
}

/// Pick the real project folder for a chat row. `project_root` wins; `project`
/// is used when it is itself an existing absolute folder. Chat profile folders
/// are never returned. Missing or relative paths are ignored.
pub fn chat_project_folder(project_root: &str, project: &str) -> Option<String> {
    for raw in [project_root, project] {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let p = std::path::Path::new(t);
        if p.is_absolute() && p.is_dir() {
            return Some(t.to_string());
        }
    }
    None
}

/// Recent project folders for the DECK launcher: existing absolute folders only,
/// de-duplicated in first-seen order, capped at `max`.
pub fn recent_projects(paths: &[String], max: usize) -> Vec<RecentProject> {
    if max == 0 {
        return Vec::new();
    }
    let mut out: Vec<RecentProject> = Vec::new();
    for raw in paths {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        let p = std::path::Path::new(t);
        if !p.is_absolute() || !p.is_dir() {
            continue;
        }
        let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let canon_str = canon.to_string_lossy().to_string();
        if out.iter().any(|r| r.path == canon_str) {
            continue;
        }
        let name = canon
            .file_name()
            .map(|n| n.to_string_lossy().trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| canon_str.clone());
        out.push(RecentProject {
            path: canon_str,
            name,
            badge: project_badge(&canon.to_string_lossy()),
        });
        if out.len() >= max {
            break;
        }
    }
    out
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

    #[test]
    fn hover_cards_show_project_and_session_details_with_safe_truncation() {
        let group = WbGroup {
            name: "BuffDeck".into(),
            path: "/home/me/work/buffdeck".into(),
            working: vec!["Kilo".into(), "Antigravity".into()],
            settled: vec!["a2".into()],
        };
        let details = ProjectDetails {
            branch: "main".into(),
            age: "2h".into(),
            computer: "RIG".into(),
        };
        let card = project_hover_card(&group, Some(&details)).unwrap();
        assert_eq!(card.kind, "project");
        assert_eq!(card.title, "BuffDeck");
        assert_eq!(card.subtitle, "/home/me/work/buffdeck");
        assert_eq!(card.lines[0], "W 2 · S 1");
        assert_eq!(card.lines[1], "main · 2h · RIG");
        assert_eq!(card.log_summary(), "project · BuffDeck");
        // Working and settled rows keep the full label and status.
        let work = session_hover_card(&group, "Antigravity", true, Some(&details)).unwrap();
        assert_eq!(work.kind, "working");
        assert_eq!(work.title, "Antigravity");
        assert!(work.subtitle.contains("BuffDeck"));
        assert!(work.subtitle.contains("/home/me/work/buffdeck"));
        assert_eq!(work.lines[0], "STATUS · WORKING");
        assert_eq!(work.lines[1], "W 2 · S 1");
        assert_eq!(work.lines[2], "main · 2h · RIG");
        let settled = session_hover_card(&group, "a2", false, None).unwrap();
        assert_eq!(settled.kind, "settled");
        assert_eq!(settled.lines[0], "STATUS · SETTLED");
        assert_eq!(settled.lines.len(), 2);
        // No details still gives counts; empty inputs are refused.
        let no_details = project_hover_card(&group, None).unwrap();
        assert_eq!(no_details.lines, vec!["W 2 · S 1".to_string()]);
        assert!(project_hover_card(&WbGroup::default(), Some(&details)).is_none());
        assert!(session_hover_card(&group, "  ", true, None).is_none());
        // Unnamed groups fall back to the folder name and a missing path note.
        let unnamed = WbGroup {
            name: String::new(),
            path: "/tmp/demo/".into(),
            ..Default::default()
        };
        let c = project_hover_card(&unnamed, None).unwrap();
        assert_eq!(c.title, "demo");
        assert_eq!(c.subtitle, "/tmp/demo/");
        let no_path = WbGroup {
            name: "NoPath".into(),
            path: String::new(),
            ..Default::default()
        };
        assert_eq!(
            project_hover_card(&no_path, None).unwrap().subtitle,
            "No folder path"
        );
        // Long and multiline text is collapsed and capped safely (char-aware).
        let long = format!("line one\nline two\t{}", "é".repeat(400));
        let big = WbGroup {
            name: long.clone(),
            path: long.clone(),
            working: vec![long.clone()],
            settled: Vec::new(),
        };
        let c = project_hover_card(&big, None).unwrap();
        assert!(!c.title.contains('\n'));
        assert!(!c.subtitle.contains('\t'));
        assert!(c.title.chars().count() <= HOVER_TITLE_MAX);
        assert!(c.subtitle.chars().count() <= HOVER_SUB_MAX);
        assert!(c.log_summary().chars().count() <= 90);
        let s = session_hover_card(&big, &long, true, None).unwrap();
        assert!(s.title.chars().count() <= HOVER_TITLE_MAX);
        assert!(!s.title.contains('\n'));
        let long_details = ProjectDetails {
            branch: "b".repeat(500),
            age: "now".into(),
            computer: "RIG".into(),
        };
        let c = project_hover_card(&group, Some(&long_details)).unwrap();
        assert!(c.lines[1].chars().count() <= HOVER_LINE_MAX);
        // Keys stay stable across index changes and reflect kind/project/label.
        assert_eq!(project_hover_key(&group), "project:/home/me/work/buffdeck");
        assert_eq!(
            session_hover_key(&group, "a2", false),
            "settled:/home/me/work/buffdeck:a2"
        );
        assert_eq!(project_hover_key(&no_path), "project:name:NoPath");
    }

    #[test]
    fn provider_hover_cards_show_state_role_model_and_caps() {
        let kilo = crate::providers::default_slot(ProviderId::Kilo);
        let card = provider_hover_card(3, &kilo, "showing").unwrap();
        assert_eq!(card.kind, "provider");
        assert_eq!(card.title, "Kilo Code");
        assert_eq!(card.subtitle, "kilo · slot 3");
        assert_eq!(card.lines[0], "STATUS · SHOWING");
        assert_eq!(card.lines[1], "ROLE · HEAVY");
        assert!(card.lines[2].starts_with("MODEL · "));
        assert_eq!(
            card.lines[3],
            "CAPS · native tool loop · computer-use (opt-in, default off)"
        );
        assert_eq!(card.log_summary(), "provider · Kilo Code");
        assert_eq!(provider_hover_key(3), "provider:3");
        // Interactive-only provider; an empty label falls back to the alias and
        // an empty model hint is left out.
        let mut oc = crate::providers::default_slot(ProviderId::OpenCode);
        oc.label = "  ".into();
        oc.model_preference = "  ".into();
        let c = provider_hover_card(2, &oc, "launch").unwrap();
        assert_eq!(c.title, "opencode");
        assert_eq!(c.subtitle, "opencode · slot 2");
        assert_eq!(c.lines[0], "STATUS · LAUNCH");
        assert_eq!(c.lines[1], "ROLE · SUPPORT");
        assert_eq!(c.lines.len(), 3);
        assert_eq!(c.lines[2], "CAPS · interactive only");
        // Reserved never gets a row; an empty state reads OFF.
        let res = crate::providers::default_slot(ProviderId::Reserved);
        assert!(provider_hover_card(7, &res, "off").is_none());
        let mut byok = crate::providers::default_slot(ProviderId::LocalByok);
        byok.label = "line one\nline two\t".into();
        let off = provider_hover_card(6, &byok, " ").unwrap();
        assert_eq!(off.title, "line one line two");
        assert_eq!(off.lines[0], "STATUS · OFF");
        // Long and multiline text is collapsed and capped safely for every part.
        let long = format!("line one\nline two\t{}", "é".repeat(400));
        let mut big = crate::providers::default_slot(ProviderId::LocalByok);
        big.label = long.clone();
        big.model_preference = long.clone();
        let c = provider_hover_card(6, &big, "running").unwrap();
        assert!(!c.title.contains('\n'));
        assert_eq!(c.subtitle, "local · slot 6");
        assert!(c.title.chars().count() <= HOVER_TITLE_MAX);
        for line in &c.lines {
            assert!(!line.contains('\n'));
            assert!(!line.contains('\t'));
            assert!(line.chars().count() <= HOVER_LINE_MAX, "{line}");
        }
        // `provider` is longer than the project/session kinds: kind + 3 + 80.
        assert!(c.log_summary().chars().count() <= "provider".len() + 3 + 80);
    }

    #[test]
    fn project_badge_marks_linked_worktrees_only() {
        let base = std::env::temp_dir().join(format!(
            "bd_wb_badge_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let main = project_badge(repo.to_str().unwrap());
        assert!(!main.is_worktree);
        assert_eq!(main.branch, "main");
        assert!(main.label.is_empty());

        let wt = base.join("repo-wt");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::create_dir_all(base.join("main-git/worktrees/repo-wt")).unwrap();
        std::fs::write(
            base.join("main-git/worktrees/repo-wt/HEAD"),
            "ref: refs/heads/buffdeck/wt1\n",
        )
        .unwrap();
        std::fs::write(base.join("main-git/worktrees/repo-wt/commondir"), "../..\n").unwrap();
        std::fs::write(wt.join(".git"), "gitdir: ../main-git/worktrees/repo-wt\n").unwrap();
        assert!(is_linked_worktree(wt.to_str().unwrap()));
        let linked = project_badge(wt.to_str().unwrap());
        assert!(linked.is_worktree);
        assert_eq!(linked.branch, "buffdeck/wt1");
        assert_eq!(linked.label, "WT");

        // A submodule uses a `.git` file with gitdir into .git/modules/ and
        // must not get the WT pill.
        let sub = base.join("repo/sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(base.join("main-git/modules/sub")).unwrap();
        std::fs::write(
            base.join("main-git/modules/sub/HEAD"),
            "ref: refs/heads/sub-branch\n",
        )
        .unwrap();
        std::fs::write(sub.join(".git"), "gitdir: ../../main-git/modules/sub\n").unwrap();
        assert!(!is_linked_worktree(sub.to_str().unwrap()));
        let sub_badge = project_badge(sub.to_str().unwrap());
        assert!(!sub_badge.is_worktree);
        assert!(sub_badge.label.is_empty());

        let plain = base.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(!is_linked_worktree(plain.to_str().unwrap()));
        let none = project_badge(plain.to_str().unwrap());
        assert!(!none.is_worktree);
        assert_eq!(none.branch, "no git");
        assert!(none.label.is_empty());
        assert!(!is_linked_worktree(""));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn recent_projects_skip_missing_dedup_and_cap() {
        let base = std::env::temp_dir().join(format!(
            "bd_wb_recent_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let a = base.join("alpha");
        let b = base.join("beta");
        std::fs::create_dir_all(a.join(".git")).unwrap();
        std::fs::write(a.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let missing = base.join("missing").to_string_lossy().to_string();
        let a_str = a.to_string_lossy().to_string();
        let b_str = b.to_string_lossy().to_string();
        assert_eq!(chat_project_folder("", ""), None);
        assert_eq!(chat_project_folder("relative/path", "also/relative"), None);
        assert_eq!(chat_project_folder(&a_str, ""), Some(a_str.clone()));
        assert_eq!(chat_project_folder("", &b_str), Some(b_str.clone()));
        let paths = vec![
            String::new(),
            "relative/folder".to_string(),
            missing,
            a_str.clone(),
            b_str.clone(),
            a_str.clone(),
        ];
        let list = recent_projects(&paths, 5);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[0].badge.branch, "main");
        assert!(!list[0].badge.is_worktree);
        assert_eq!(list[1].name, "beta");
        assert_eq!(list[1].badge.branch, "no git");
        let capped = recent_projects(&paths, 1);
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0].name, "alpha");
        assert!(recent_projects(&paths, 0).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
