//! Pure WORKBENCH grouping model: grouped project sidebar, provider rows, and
//! the Chat/Code switch. No UI, no I/O; easy to test and to reuse in Astra 6.3.

use crate::providers::{ProviderId, ProviderSlot, SlotRole};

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
/// provider runs) are grouped under the project they belong to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WbGroup {
    pub name: String,
    pub path: String,
    /// Labels of sessions in this group (chat tab names, code folder, provider
    /// labels). Empty groups are still shown so a project is never hidden.
    pub items: Vec<String>,
    pub active: usize,
}

/// Build project groups from named inputs. Duplicate names merge and keep the
/// first non-empty path. Order is preserved: the caller puts the active project
/// first, then the most recent ones.
pub fn group_projects(
    entries: &[(String, String, Vec<String>)],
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
            for it in items {
                if !g.items.contains(it) {
                    g.items.push(it.clone());
                }
            }
        } else if out.len() < cap {
            out.push(WbGroup {
                name: display,
                path: path.trim().to_string(),
                items: items.clone(),
                active: 0,
            });
        }
    }
    out
}

/// One compact provider row at the bottom of the WORKBENCH sidebar. Freebuff
/// is shown as the human-started CLI; Desktop stays a monitor row; off slots
/// are dimmed but never hidden, so the 8-slot map is always obvious.
#[derive(Clone, Debug, PartialEq, Eq)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::default_slots;

    #[test]
    fn groups_merge_duplicates_and_use_folder_when_unnamed() {
        let entries = vec![
            ("".into(), "/home/me/app".into(), vec!["a1".into()]),
            ("BuffDeck".into(), "/src/buffdeck".into(), vec!["a2".into()]),
            (
                "BuffDeck".into(),
                "".into(),
                vec!["Kilo".into(), "a2".into()],
            ),
        ];
        let g = group_projects(&entries, 12);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].name, "app");
        assert_eq!(g[1].name, "BuffDeck");
        assert_eq!(g[1].items, vec!["a2".to_string(), "Kilo".to_string()]);
        assert_eq!(g[1].path, "/src/buffdeck");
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
}
