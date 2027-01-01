//! Action registry: one list of screens, shortcuts, and palette actions.
//!
//! The command palette (Ctrl+K), global shortcuts, the F1 shortcut sheet, and
//! the CONFIG ABOUT & SHORTCUTS card all read from this registry, so they
//! cannot drift apart.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The screens in rail order. `Ctrl+1`..`Ctrl+N` follow this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Screen {
    Workbench,
    Deck,
    Fleet,
    Stats,
    History,
    Config,
    Messages,
    Prompts,
    Visual,
    A2a,
    Code,
}

impl Screen {
    pub fn id(self) -> &'static str {
        match self {
            Screen::Workbench => "workbench",
            Screen::Deck => "deck",
            Screen::Fleet => "fleet",
            Screen::Stats => "stats",
            Screen::History => "history",
            Screen::Config => "config",
            Screen::Messages => "messages",
            Screen::Prompts => "prompts",
            Screen::Visual => "visual",
            Screen::A2a => "a2a",
            Screen::Code => "code",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Screen::Workbench => "Workbench",
            Screen::Deck => "Deck",
            Screen::Fleet => "Fleet",
            Screen::Stats => "Stats",
            Screen::History => "History",
            Screen::Config => "Config",
            Screen::Messages => "Messages",
            Screen::Prompts => "Prompts",
            Screen::Visual => "Visual Overview",
            Screen::A2a => "Agents",
            Screen::Code => "Code Workspace",
        }
    }
}

static SCREENS: [Screen; 11] = [
    Screen::Deck,
    Screen::Fleet,
    Screen::Stats,
    Screen::History,
    Screen::Config,
    Screen::Messages,
    Screen::Prompts,
    Screen::Visual,
    Screen::A2a,
    Screen::Code,
    Screen::Workbench,
];

/// The screens in rail order.
pub fn screens() -> &'static [Screen] {
    &SCREENS
}

/// One command in the registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    /// Stable identifier used by the app to run the action.
    pub id: &'static str,
    /// Short imperative label shown in the palette, sheet, and about card.
    pub title: &'static str,
    /// Palette section name.
    pub group: &'static str,
    /// Key binding in normalized form (`ctrl-k`, `alt-1`, `f1`), if any.
    pub key: Option<&'static str>,
    /// Screen the action belongs to, if any.
    pub screen: Option<Screen>,
}

static ACTIONS: [Action; 57] = [
    Action {
        id: "go-workbench",
        title: "Go to Workbench (all agents, grouped projects, Chat/Code)",
        group: "Screens",
        key: Some("ctrl-shift-w"),
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "go-deck",
        title: "Go to Deck",
        group: "Screens",
        key: Some("ctrl-1"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "go-fleet",
        title: "Go to Fleet",
        group: "Screens",
        key: Some("ctrl-2"),
        screen: Some(Screen::Fleet),
    },
    Action {
        id: "go-stats",
        title: "Go to Stats",
        group: "Screens",
        key: Some("ctrl-3"),
        screen: Some(Screen::Stats),
    },
    Action {
        id: "go-history",
        title: "Go to History",
        group: "Screens",
        key: Some("ctrl-4"),
        screen: Some(Screen::History),
    },
    Action {
        id: "go-config",
        title: "Go to Config",
        group: "Screens",
        key: Some("ctrl-5"),
        screen: Some(Screen::Config),
    },
    Action {
        id: "go-messages",
        title: "Go to Messages",
        group: "Screens",
        key: Some("ctrl-6"),
        screen: Some(Screen::Messages),
    },
    Action {
        id: "go-prompts",
        title: "Go to Prompts (saved queues and recovered prompts)",
        group: "Screens",
        key: Some("ctrl-7"),
        screen: Some(Screen::Prompts),
    },
    Action {
        id: "go-visual",
        title: "Go to Visual Overview (desktop-style chats and graphical chat view)",
        group: "Screens",
        key: Some("ctrl-8"),
        screen: Some(Screen::Visual),
    },
    Action {
        id: "go-a2a",
        title: "Go to Agents (a2a shared mailbox)",
        group: "Screens",
        key: Some("ctrl-9"),
        screen: Some(Screen::A2a),
    },
    Action {
        id: "go-code",
        title: "Go to Code (project files, git changes, commands, worktrees)",
        group: "Screens",
        key: Some("ctrl-0"),
        screen: Some(Screen::Code),
    },
    Action {
        id: "tab-1",
        title: "Switch to Account 1",
        group: "Account tabs",
        key: Some("alt-1"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "tab-2",
        title: "Switch to Account 2",
        group: "Account tabs",
        key: Some("alt-2"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "tab-3",
        title: "Switch to Account 3",
        group: "Account tabs",
        key: Some("alt-3"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "tab-4",
        title: "Switch to Account 4",
        group: "Account tabs",
        key: Some("alt-4"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "new-chat",
        title: "New chat in this account",
        group: "Account tabs",
        key: Some("alt-n"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "next-chat",
        title: "Next chat tab",
        group: "Account tabs",
        key: Some("alt-right"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "prev-chat",
        title: "Previous chat tab",
        group: "Account tabs",
        key: Some("alt-left"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "open-brain",
        title: "Open the brain (control all projects)",
        group: "Brain",
        key: Some("ctrl-shift-b"),
        screen: None,
    },
    Action {
        id: "brain-away",
        title: "Toggle away mode for the brain",
        group: "Brain",
        key: None,
        screen: None,
    },
    Action {
        id: "toggle-queue",
        title: "Toggle prompt queue (opt-in; holds prompts until each turn ends)",
        group: "Queue",
        key: None,
        screen: None,
    },
    Action {
        id: "session-start",
        title: "Start session",
        group: "Session",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "session-restart",
        title: "Restart session",
        group: "Session",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "session-stop",
        title: "Stop session",
        group: "Session",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "focus-message-box",
        title: "Focus message box",
        group: "Messages",
        key: Some("ctrl-shift-m"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "send-clipboard-message",
        title: "Send clipboard as message",
        group: "Messages",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "cancel-waiting-message",
        title: "Cancel waiting message",
        group: "Messages",
        key: None,
        screen: Some(Screen::Fleet),
    },
    Action {
        id: "retry-dropped-message",
        title: "Retry dropped message",
        group: "Messages",
        key: None,
        screen: Some(Screen::Fleet),
    },
    Action {
        id: "switch-theme",
        title: "Switch theme",
        group: "Appearance",
        key: None,
        screen: Some(Screen::Config),
    },
    Action {
        id: "toggle-share-lan",
        title: "Toggle SHARE ON LAN",
        group: "Fleet",
        key: None,
        screen: Some(Screen::Config),
    },
    Action {
        id: "open-layout-editor",
        title: "Open layout editor",
        group: "Layout",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "copy-chat-id",
        title: "Copy chat ID",
        group: "History",
        key: None,
        screen: Some(Screen::History),
    },
    Action {
        id: "desk-open",
        title: "Open desk: Freebuff Desktop + terminal beside BuffDeck",
        group: "Desktop",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "desk-show",
        title: "Show Freebuff Desktop window",
        group: "Desktop",
        key: None,
        screen: Some(Screen::Deck),
    },
    Action {
        id: "import-latest-chat",
        title: "Import latest CLI chat",
        group: "History",
        key: Some("ctrl-shift-i"),
        screen: Some(Screen::Deck),
    },
    Action {
        id: "new-project",
        title: "New project…",
        group: "Project",
        key: None,
        screen: None,
    },
    Action {
        id: "open-projmap",
        title: "Open ProjMap",
        group: "Project",
        key: None,
        screen: None,
    },
    Action {
        id: "send-to-pc",
        title: "Send current project to PC (shared clipboard)",
        group: "Project",
        key: None,
        screen: None,
    },
    Action {
        id: "flow-init",
        title: "Workflow: set up Flowkit docs and skills in this project",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-grill",
        title: "Workflow: grill the idea (fresh Freebuff chat)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-glossary",
        title: "Workflow: sharpen the glossary (GLOSSARY.md)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-adr",
        title: "Workflow: write an ADR (docs/adr)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-spec",
        title: "Workflow: write a spec (docs/specs)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-tickets",
        title: "Workflow: split the spec into tickets (docs/tickets)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-implement",
        title: "Workflow: implement the next ready ticket in a fresh worktree chat",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-review",
        title: "Workflow: two-axis review (Standards + Spec)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-retro",
        title: "Workflow: retro and improve the agent environment",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "flow-arch",
        title: "Workflow: improve architecture (deep modules, one PR)",
        group: "Workflow",
        key: None,
        screen: Some(Screen::Workbench),
    },
    Action {
        id: "open-palette",
        title: "Open command palette",
        group: "Help",
        key: Some("ctrl-k"),
        screen: None,
    },
    Action {
        id: "show-shortcuts",
        title: "Show shortcuts",
        group: "Help",
        key: Some("f1"),
        screen: None,
    },
    Action {
        id: "one-home",
        title: "Open ONE Home",
        group: "ONE",
        key: Some("ctrl-f2"),
        screen: None,
    },
    Action {
        id: "one-board",
        title: "Open ONE Board",
        group: "ONE",
        key: Some("ctrl-f3"),
        screen: None,
    },
    Action {
        id: "one-team",
        title: "Open ONE Team",
        group: "ONE",
        key: Some("ctrl-f4"),
        screen: None,
    },
    Action {
        id: "one-agents",
        title: "Open ONE Agents",
        group: "ONE",
        key: Some("ctrl-f5"),
        screen: None,
    },
    Action {
        id: "one-workers",
        title: "Open ONE Workers",
        group: "ONE",
        key: Some("ctrl-f6"),
        screen: None,
    },
    Action {
        id: "one-settings",
        title: "Open ONE Settings",
        group: "ONE",
        key: Some("ctrl-f7"),
        screen: None,
    },
    Action {
        id: "open-needs-you",
        title: "Open NEEDS YOU (decisions waiting for you)",
        group: "Needs you",
        key: Some("ctrl-shift-n"),
        screen: None,
    },
];

/// Every action in registry order.
pub fn actions() -> &'static [Action] {
    &ACTIONS
}

/// Normalize a key binding: lowercase, `+` becomes `-`, no spaces.
pub fn normalize_key(key: &str) -> String {
    key.trim()
        .to_ascii_lowercase()
        .replace('+', "-")
        .replace(' ', "")
}

/// Palette search: case-insensitive; every word of the query must match a
/// substring of the action title, id, or group. An empty query returns all
/// actions in registry order.
pub fn search(query: &str) -> Vec<&'static Action> {
    let words: Vec<String> = query
        .split_whitespace()
        .map(|w| w.to_ascii_lowercase())
        .collect();
    ACTIONS
        .iter()
        .filter(|a| {
            if words.is_empty() {
                return true;
            }
            let title = a.title.to_ascii_lowercase();
            let id = a.id.to_ascii_lowercase();
            let group = a.group.to_ascii_lowercase();
            words
                .iter()
                .all(|w| title.contains(w) || id.contains(w) || group.contains(w))
        })
        .collect()
}

/// Effective key for an action under one override map: the mapped key when
/// present, else the action's default key.
pub fn effective_key_with(overrides: &BTreeMap<String, String>, action: &Action) -> Option<String> {
    overrides
        .get(action.id)
        .cloned()
        .or_else(|| action.key.map(normalize_key))
}

/// Effective key for an action using the saved keymap (`keymap.json`).
pub fn effective_key(action: &Action) -> Option<String> {
    crate::keymap::override_key(action.id).or_else(|| action.key.map(normalize_key))
}

/// Find the action bound to a key under one override map. An override wins if
/// two actions resolve to the same key.
pub fn by_key_with(overrides: &BTreeMap<String, String>, key: &str) -> Option<&'static Action> {
    let want = normalize_key(key);
    let mut best: Option<&'static Action> = None;
    for a in ACTIONS.iter() {
        if effective_key_with(overrides, a).as_deref() == Some(want.as_str()) {
            if overrides.contains_key(a.id) {
                return Some(a);
            }
            if best.is_none() {
                best = Some(a);
            }
        }
    }
    best
}

/// Find the action bound to a key (for example `Ctrl+K`, `ctrl+k`, `F1`).
/// Remapped shortcuts from `keymap.json` are honored; remapped defaults stop
/// matching their old key.
pub fn by_key(key: &str) -> Option<&'static Action> {
    let overrides = crate::keymap::overrides();
    by_key_with(&overrides, key)
}

/// Display form of a key binding: `ctrl-shift-m` -> `Ctrl+Shift+M`, `f1` -> `F1`.
pub fn pretty_key(key: &str) -> String {
    normalize_key(key)
        .split('-')
        .map(|part| match part {
            "ctrl" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(c) => c.to_uppercase().to_string() + chars.as_str(),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Key and title rows under one override map, in registry order.
#[allow(dead_code)]
pub fn shortcut_rows_with(overrides: &BTreeMap<String, String>) -> Vec<(String, &'static str)> {
    ACTIONS
        .iter()
        .filter_map(|a| effective_key_with(overrides, a).map(|k| (k, a.title)))
        .collect()
}

/// Key and title rows for the F1 shortcut sheet and the ABOUT card, in
/// registry order, with saved remaps applied.
#[allow(dead_code)]
pub fn shortcut_rows() -> Vec<(String, &'static str)> {
    let overrides = crate::keymap::overrides();
    shortcut_rows_with(&overrides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_action_has_unique_id_title_and_key() {
        let mut ids = HashSet::new();
        let mut keys = HashSet::new();
        for a in actions() {
            assert!(!a.id.is_empty(), "action id must not be empty");
            assert!(!a.title.is_empty(), "action {} needs a title", a.id);
            assert!(!a.group.is_empty(), "action {} needs a group", a.id);
            assert!(ids.insert(a.id), "duplicate action id {}", a.id);
            if let Some(k) = a.key {
                let norm = normalize_key(k);
                assert!(!norm.is_empty(), "action {} has an empty key", a.id);
                assert!(keys.insert(norm.clone()), "duplicate key binding {}", norm);
            }
        }
    }

    #[test]
    fn screens_have_go_actions_in_rail_order() {
        for (i, screen) in screens().iter().enumerate() {
            let id = format!("go-{}", screen.id());
            let action = actions()
                .iter()
                .find(|a| a.id == id)
                .unwrap_or_else(|| panic!("missing action {} for screen {:?}", id, screen));
            assert_eq!(action.screen, Some(*screen));
            let key = if *screen == Screen::Code {
                "ctrl-0".to_string()
            } else if *screen == Screen::Workbench {
                "ctrl-shift-w".to_string()
            } else {
                format!("ctrl-{}", i + 1)
            };
            assert_eq!(action.key.map(normalize_key), Some(key.clone()));
            assert_eq!(by_key(&key).map(|a| a.id), Some(id.as_str()));
        }
        assert_eq!(screens().len(), 11);
        assert_eq!(Screen::Workbench.label(), "Workbench");
        assert_eq!(Screen::Workbench.id(), "workbench");
        assert_eq!(by_key("ctrl-shift-w").map(|a| a.id), Some("go-workbench"));
        assert_eq!(Screen::Deck.label(), "Deck");
        assert_eq!(Screen::Config.id(), "config");
        assert_eq!(Screen::Messages.id(), "messages");
        assert_eq!(Screen::Messages.label(), "Messages");
        assert_eq!(Screen::Prompts.id(), "prompts");
        assert_eq!(Screen::Prompts.label(), "Prompts");
        assert_eq!(Screen::Visual.id(), "visual");
        assert_eq!(Screen::Visual.label(), "Visual Overview");
        assert_eq!(by_key("ctrl-7").map(|a| a.id), Some("go-prompts"));
        assert_eq!(by_key("ctrl-8").map(|a| a.id), Some("go-visual"));
        assert_eq!(Screen::A2a.id(), "a2a");
        assert_eq!(Screen::A2a.label(), "Agents");
        assert_eq!(by_key("ctrl-9").map(|a| a.id), Some("go-a2a"));
        assert_eq!(Screen::Code.id(), "code");
        assert_eq!(Screen::Code.label(), "Code Workspace");
        assert_eq!(by_key("ctrl-0").map(|a| a.id), Some("go-code"));
    }

    #[test]
    fn one_destinations_are_searchable_and_have_unique_defaults() {
        for (index, name) in ["home", "board", "team", "agents", "workers", "settings"]
            .iter()
            .enumerate()
        {
            let id = format!("one-{name}");
            let key = format!("ctrl-f{}", index + 2);
            assert_eq!(by_key_with(&BTreeMap::new(), &key).unwrap().id, id);
            assert!(search(&format!("one {name}")).iter().any(|a| a.id == id));
        }
    }

    #[test]
    fn search_finds_actions_by_partial_words() {
        let all = search("");
        assert_eq!(all.len(), actions().len());
        let ids = |q: &str| -> Vec<&'static str> { search(q).into_iter().map(|a| a.id).collect() };
        assert!(ids("clip mess").contains(&"send-clipboard-message"));
        assert!(ids("send clip").contains(&"send-clipboard-message"));
        assert!(ids("lay").contains(&"open-layout-editor"));
        assert!(ids("RESTART").contains(&"session-restart"));
        assert!(ids("theme").contains(&"switch-theme"));
        assert!(ids("go fleet").contains(&"go-fleet"));
        assert!(ids("zzzz-nothing").is_empty());
        assert!(ids("clipboard nonsense").is_empty());
    }

    #[test]
    fn chat_tab_actions_have_their_keys() {
        let find = |id: &str| actions().iter().find(|a| a.id == id).unwrap();
        for (id, key, title) in [
            ("new-chat", "alt-n", "New chat in this account"),
            ("next-chat", "alt-right", "Next chat tab"),
            ("prev-chat", "alt-left", "Previous chat tab"),
        ] {
            let a = find(id);
            assert_eq!(a.key, Some(key));
            assert_eq!(a.group, "Account tabs");
            assert_eq!(a.title, title);
            assert_eq!(a.screen, Some(Screen::Deck));
            assert_eq!(by_key(key).map(|a| a.id), Some(id));
        }
        assert_eq!(actions().len(), 57);
        let needs_you = find("open-needs-you");
        assert_eq!(needs_you.key, Some("ctrl-shift-n"));
        assert_eq!(needs_you.group, "Needs you");
        assert_eq!(by_key("ctrl-shift-n").map(|a| a.id), Some("open-needs-you"));
        let brain = find("open-brain");
        assert_eq!(brain.key, Some("ctrl-shift-b"));
        assert_eq!(brain.group, "Brain");
        assert_eq!(brain.screen, None);
        assert_eq!(by_key("ctrl-shift-b").map(|a| a.id), Some("open-brain"));
        let away = find("brain-away");
        assert_eq!(away.key, None);
        assert_eq!(away.group, "Brain");
        let queue = find("toggle-queue");
        assert_eq!(queue.key, None);
        assert_eq!(queue.group, "Queue");
        assert_eq!(queue.screen, None);
    }

    #[test]
    fn workflow_actions_cover_every_flowkit_step() {
        for step in crate::flowkit::FLOW_STEPS {
            let id = format!("flow-{step}");
            let action = actions()
                .iter()
                .find(|a| a.id == id)
                .unwrap_or_else(|| panic!("missing workflow action {id}"));
            assert_eq!(action.group, "Workflow");
            assert_eq!(action.screen, Some(Screen::Workbench));
            assert!(action.key.is_none());
            assert!(ids_for("workflow").contains(&action.id));
        }
        assert_eq!(
            actions().iter().filter(|a| a.group == "Workflow").count(),
            crate::flowkit::FLOW_STEPS.len()
        );
    }

    fn ids_for(q: &str) -> Vec<&'static str> {
        search(q).into_iter().map(|a| a.id).collect()
    }

    #[test]
    fn by_key_normalizes_case_and_plus() {
        assert_eq!(by_key("Ctrl+K").map(|a| a.id), Some("open-palette"));
        assert_eq!(by_key("ctrl+k").map(|a| a.id), Some("open-palette"));
        assert_eq!(by_key("F1").map(|a| a.id), Some("show-shortcuts"));
        assert_eq!(by_key("alt-3").map(|a| a.id), Some("tab-3"));
        assert_eq!(
            by_key("ctrl-shift-m").map(|a| a.id),
            Some("focus-message-box")
        );
        assert!(by_key("ctrl-z").is_none());
    }

    #[test]
    fn shortcut_rows_match_registry_keys() {
        let rows = shortcut_rows();
        let with_keys: Vec<_> = actions().iter().filter(|a| a.key.is_some()).collect();
        assert_eq!(rows.len(), with_keys.len());
        for (key, title) in &rows {
            let action = by_key(key).expect("row key must resolve");
            assert_eq!(action.title, *title);
        }
        assert!(
            rows.iter()
                .any(|(k, t)| k == "ctrl-k" && *t == "Open command palette")
        );
        assert!(
            rows.iter()
                .any(|(k, t)| k == "f1" && *t == "Show shortcuts")
        );
    }

    #[test]
    fn override_map_remaps_action_keys_and_rows() {
        let mut km = crate::keymap::KeyMap::default();
        km.set_key("open-palette", "Ctrl+Alt+P").unwrap();
        let o = &km.keys;
        assert_eq!(
            by_key_with(o, "ctrl-alt-p").map(|a| a.id),
            Some("open-palette")
        );
        assert!(by_key_with(o, "ctrl-k").is_none());
        assert_eq!(by_key_with(o, "Ctrl+0").map(|a| a.id), Some("go-code"));
        let rows = shortcut_rows_with(o);
        assert!(
            rows.iter()
                .any(|(k, t)| k == "ctrl-alt-p" && *t == "Open command palette")
        );
        assert!(!rows.iter().any(|(k, _)| k == "ctrl-k"));
        let action = actions().iter().find(|a| a.id == "open-palette").unwrap();
        assert_eq!(effective_key_with(o, action), Some("ctrl-alt-p".into()));
        // Resetting drops the override and restores the default row.
        let mut km2 = km.clone();
        km2.reset_all();
        assert_eq!(
            by_key_with(&km2.keys, "ctrl-k").map(|a| a.id),
            Some("open-palette")
        );
    }

    #[test]
    fn pretty_key_shows_modifier_names() {
        assert_eq!(pretty_key("ctrl-k"), "Ctrl+K");
        assert_eq!(pretty_key("ctrl-shift-m"), "Ctrl+Shift+M");
        assert_eq!(pretty_key("alt-1"), "Alt+1");
        assert_eq!(pretty_key("f1"), "F1");
        assert_eq!(pretty_key("Ctrl+1"), "Ctrl+1");
    }
}
