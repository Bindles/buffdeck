//! WORKBENCH sidebar hover-card model.

use super::{ProjectDetails, WbGroup};
use crate::providers::{ProviderId, ProviderSlot, SlotRole};
use crate::util::one_line;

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
