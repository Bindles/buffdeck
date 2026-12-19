//! Remappable global shortcuts (DP-B3).
//!
//! Overrides live in `<buffdeck_home>/keymap.json` (version 1, atomic write,
//! 0600). Action ids come from `actions::actions()`; keys use the same
//! normalized form (`ctrl-k`, `alt-1`, `f1`). Conflicts and invalid keys are
//! refused and leave the saved map unchanged.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::actions::{self, Action};

const FILE_VERSION: u32 = 1;

fn file_version() -> u32 {
    FILE_VERSION
}

/// On-disk shape of `keymap.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
struct KeyMapFile {
    #[serde(default = "file_version")]
    version: u32,
    #[serde(default)]
    keys: BTreeMap<String, String>,
}

/// Parsed shortcut overrides (action id -> canonical key).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyMap {
    pub keys: BTreeMap<String, String>,
}

pub fn keymap_path() -> PathBuf {
    crate::config::buffdeck_home().join("keymap.json")
}

/// Canonical form of a user shortcut: modifiers in `ctrl`, `alt`, `shift`
/// order plus one key. Allowed: Ctrl/Alt plus a letter, digit, or named key;
/// F1–F12 alone (or with Ctrl/Alt). Shift is kept for normal keys and dropped
/// for function keys, like the keystroke decoder in `app.rs`.
pub fn canonical_key(raw: &str) -> Result<String, String> {
    let norm = actions::normalize_key(raw);
    if norm.is_empty() {
        return Err("Enter a key such as Ctrl+Alt+K or F2.".into());
    }
    let raw_parts: Vec<&str> = norm.split('-').collect();
    if raw_parts.iter().any(|p| p.is_empty()) {
        return Err("Use a key such as Ctrl+Alt+K or F2.".into());
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    for part in &raw_parts[..raw_parts.len() - 1] {
        match *part {
            "ctrl" | "control" | "cmd" | "command" | "platform" | "super" | "meta" => {
                if ctrl {
                    return Err("List each modifier once.".into());
                }
                ctrl = true;
            }
            "alt" | "option" => {
                if alt {
                    return Err("List each modifier once.".into());
                }
                alt = true;
            }
            "shift" => {
                if shift {
                    return Err("List each modifier once.".into());
                }
                shift = true;
            }
            other => return Err(format!("Unknown modifier \"{}\".", other)),
        }
    }
    let last = raw_parts.last().copied().unwrap_or("");
    if last.is_empty() || matches!(last, "ctrl" | "alt" | "shift" | "control") {
        return Err("Add a key after the modifier, such as Ctrl+K.".into());
    }
    let is_fkey = match last.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if (1..=12).contains(&n) && last.len() <= 3 => true,
        _ => false,
    };
    if !is_fkey {
        if !ctrl && !alt {
            return Err("Use Ctrl or Alt plus a key, or F1–F12.".into());
        }
        let ok_single = last.chars().count() == 1 && !last.chars().any(|c| c.is_control());
        let named = matches!(
            last,
            "left"
                | "right"
                | "up"
                | "down"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "tab"
                | "enter"
                | "escape"
                | "backspace"
                | "delete"
                | "insert"
                | "space"
        );
        if !ok_single && !named {
            return Err(format!("Unknown key \"{}\".", last));
        }
    }
    let mut out = String::new();
    if ctrl {
        out.push_str("ctrl-");
    }
    if alt {
        out.push_str("alt-");
    }
    if shift && !is_fkey {
        out.push_str("shift-");
    }
    out.push_str(last);
    Ok(out)
}

fn effective_with(keys: &BTreeMap<String, String>, action: &Action) -> Option<String> {
    keys.get(action.id)
        .cloned()
        .or_else(|| action.key.map(actions::normalize_key))
}

impl KeyMap {
    /// Read overrides from one file. Missing, corrupt, or wrong-version files
    /// give an empty map; unknown ids, invalid keys, and conflicting overrides
    /// are dropped.
    pub fn load_from(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let Ok(file) = serde_json::from_str::<KeyMapFile>(&text) else {
            return Self::default();
        };
        if file.version != FILE_VERSION {
            return Self::default();
        }
        Self {
            keys: Self::sanitize(file.keys),
        }
    }

    /// Drop unknown action ids, invalid keys, defaults written as overrides,
    /// and overrides that collide in the resolved effective key map. All raw
    /// overrides are considered together so one override can claim a default
    /// key freed by another (for example `go-code=ctrl-k` while `open-palette`
    /// moves to `ctrl-alt-p`). When keys still collide, an action keeping its
    /// default beats an override, and among overrides registry order wins; the
    /// dropped action falls back to its default.
    pub fn sanitize(raw: BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        for a in actions::actions() {
            let Some(default_key) = a.key else { continue };
            let Some(raw_key) = raw.get(a.id) else {
                continue;
            };
            let Ok(key) = canonical_key(raw_key) else {
                continue;
            };
            if key == actions::normalize_key(default_key) {
                continue;
            }
            out.insert(a.id.to_string(), key);
        }
        loop {
            let mut by_key: BTreeMap<String, Vec<&'static Action>> = BTreeMap::new();
            for a in actions::actions() {
                if let Some(k) = effective_with(&out, a) {
                    by_key.entry(k).or_default().push(a);
                }
            }
            let mut drop_ids: Vec<&'static str> = Vec::new();
            for users in by_key.values().filter(|u| u.len() > 1) {
                if let Some(holder) = users.iter().find(|a| !out.contains_key(a.id)) {
                    for a in users {
                        if a.id != holder.id && out.contains_key(a.id) {
                            drop_ids.push(a.id);
                        }
                    }
                } else {
                    for a in users.iter().skip(1) {
                        drop_ids.push(a.id);
                    }
                }
            }
            if drop_ids.is_empty() {
                break;
            }
            drop_ids.sort_unstable();
            drop_ids.dedup();
            for id in drop_ids {
                out.remove(id);
            }
        }
        out
    }

    /// Atomic write (0600 on Unix). Missing parent folders are created.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = KeyMapFile {
            version: FILE_VERSION,
            keys: self.keys.clone(),
        };
        let text = serde_json::to_string_pretty(&file).unwrap_or_default();
        let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
        fs::write(&tmp, text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Key currently shown for an action (override, else its default).
    pub fn effective_key(&self, action: &Action) -> Option<String> {
        effective_with(&self.keys, action)
    }

    /// Find the action bound to a key, honoring overrides.
    #[allow(dead_code)]
    pub fn by_key(&self, key: &str) -> Option<&'static Action> {
        let want = actions::normalize_key(key);
        let mut best: Option<&'static Action> = None;
        for a in actions::actions() {
            if self.effective_key(a).as_deref() == Some(want.as_str()) {
                if self.keys.contains_key(a.id) {
                    return Some(a);
                }
                if best.is_none() {
                    best = Some(a);
                }
            }
        }
        best
    }

    /// Change one action's key. Rejects unknown actions, actions without a
    /// default shortcut, invalid keys, and keys already used by another action.
    pub fn set_key(&mut self, action_id: &str, raw_key: &str) -> Result<(), String> {
        let Some(action) = actions::actions().iter().find(|a| a.id == action_id) else {
            return Err(format!("Unknown action \"{}\".", action_id));
        };
        let Some(default_key) = action.key else {
            return Err(format!(
                "\"{}\" has no default shortcut to remap.",
                action.title
            ));
        };
        let key = canonical_key(raw_key)?;
        for other in actions::actions() {
            if other.id == action_id {
                continue;
            }
            if self.effective_key(other).as_deref() == Some(key.as_str()) {
                return Err(format!(
                    "{} is already used by \"{}\".",
                    actions::pretty_key(&key),
                    other.title
                ));
            }
        }
        if key == actions::normalize_key(default_key) {
            self.keys.remove(action_id);
        } else {
            self.keys.insert(action_id.to_string(), key);
        }
        Ok(())
    }

    /// Remove one action's override (back to its default) and re-resolve the
    /// remaining overrides, so a takeover of the restored default key is
    /// dropped too. Returns true when the keymap changed.
    pub fn clear_key(&mut self, action_id: &str) -> bool {
        if self.keys.remove(action_id).is_none() {
            return false;
        }
        self.keys = Self::sanitize(std::mem::take(&mut self.keys));
        true
    }

    /// Remove every override. Returns how many were removed.
    pub fn reset_all(&mut self) -> usize {
        let n = self.keys.len();
        self.keys.clear();
        n
    }

    #[allow(dead_code)]
    pub fn has_override(&self, action_id: &str) -> bool {
        self.keys.contains_key(action_id)
    }

    /// Bound shortcuts in registry order: `(effective_key, title)`.
    #[allow(dead_code)]
    pub fn rows(&self) -> Vec<(String, &'static str)> {
        actions::actions()
            .iter()
            .filter_map(|a| self.effective_key(a).map(|k| (k, a.title)))
            .collect()
    }
}

struct Runtime {
    path: PathBuf,
    map: KeyMap,
}

static RUNTIME: OnceLock<Mutex<Option<Runtime>>> = OnceLock::new();

fn runtime_slot() -> &'static Mutex<Option<Runtime>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn with_runtime<T>(f: impl FnOnce(&Path, &mut KeyMap) -> T) -> T {
    let path = keymap_path();
    let mut guard = runtime_slot().lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard.as_ref().map(|r| r.path != path).unwrap_or(true);
    if stale {
        let map = KeyMap::load_from(&path);
        *guard = Some(Runtime {
            path: path.clone(),
            map,
        });
    }
    let rt = guard.as_mut().expect("runtime keymap loaded");
    f(&rt.path, &mut rt.map)
}

fn with_map<T>(f: impl FnOnce(&KeyMap) -> T) -> T {
    let path = keymap_path();
    let mut guard = runtime_slot().lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard.as_ref().map(|r| r.path != path).unwrap_or(true);
    if stale {
        let map = KeyMap::load_from(&path);
        *guard = Some(Runtime {
            path: path.clone(),
            map,
        });
    }
    let rt = guard.as_ref().expect("runtime keymap loaded");
    f(&rt.map)
}

/// Saved overrides (action id -> key), cloned for render loops.
pub fn overrides() -> BTreeMap<String, String> {
    with_map(|m| m.keys.clone())
}

/// The saved override for one action, if any. Callers fall back to the
/// action's default key.
pub fn override_key(action_id: &str) -> Option<String> {
    with_map(|m| m.keys.get(action_id).cloned())
}

pub fn has_override(action_id: &str) -> bool {
    with_map(|m| m.keys.contains_key(action_id))
}

pub fn override_count() -> usize {
    with_map(|m| m.keys.len())
}

/// Save a remap for one action. Errors leave both memory and disk unchanged.
pub fn set_key(action_id: &str, raw_key: &str) -> Result<(), String> {
    with_runtime(|path, map| {
        let mut next = map.clone();
        next.set_key(action_id, raw_key)?;
        if next == *map {
            return Ok(());
        }
        next.save_to(path)
            .map_err(|e| format!("Could not save keymap.json: {}", e))?;
        *map = next;
        Ok(())
    })
}

/// Remove one action's override. Returns true when one was removed.
pub fn clear_key(action_id: &str) -> Result<bool, String> {
    with_runtime(|path, map| {
        let mut next = map.clone();
        if !next.clear_key(action_id) {
            return Ok(false);
        }
        next.save_to(path)
            .map_err(|e| format!("Could not save keymap.json: {}", e))?;
        *map = next;
        Ok(true)
    })
}

/// Remove every override. Returns how many were removed.
pub fn reset_all() -> Result<usize, String> {
    with_runtime(|path, map| {
        let mut next = map.clone();
        let n = next.reset_all();
        if n == 0 {
            return Ok(0);
        }
        next.save_to(path)
            .map_err(|e| format!("Could not save keymap.json: {}", e))?;
        *map = next;
        Ok(n)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn temp_path(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_keymap_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("keymap.json")
    }

    #[test]
    fn canonical_key_accepts_combos_and_refuses_bad_keys() {
        assert_eq!(canonical_key("Ctrl+K").unwrap(), "ctrl-k");
        assert_eq!(canonical_key("ctrl+alt+k").unwrap(), "ctrl-alt-k");
        assert_eq!(canonical_key("Shift+Ctrl+M").unwrap(), "ctrl-shift-m");
        assert_eq!(canonical_key("F2").unwrap(), "f2");
        assert_eq!(canonical_key("Ctrl+F12").unwrap(), "ctrl-f12");
        assert_eq!(canonical_key("Alt+Left").unwrap(), "alt-left");
        assert!(canonical_key("k").is_err());
        assert!(canonical_key("Shift+K").is_err());
        assert!(canonical_key("").is_err());
        assert!(canonical_key("Ctrl+").is_err());
        assert!(canonical_key("Ctrl+Banana").is_err());
        assert!(canonical_key("F13").is_err());
        assert!(canonical_key("Ctrl+Ctrl+K").is_err());
    }

    #[test]
    fn override_remaps_by_key_and_default_stops_matching() {
        let mut km = KeyMap::default();
        km.set_key("open-palette", "Ctrl+Alt+P").unwrap();
        assert_eq!(km.by_key("ctrl-alt-p").map(|a| a.id), Some("open-palette"));
        assert!(
            km.by_key("ctrl-k").is_none(),
            "a remapped default key must stop matching"
        );
        let action = actions::actions()
            .iter()
            .find(|a| a.id == "open-palette")
            .unwrap();
        assert_eq!(km.effective_key(action), Some("ctrl-alt-p".into()));
        // Setting the default again removes the override.
        km.set_key("open-palette", "ctrl+k").unwrap();
        assert!(!km.has_override("open-palette"));
        assert_eq!(km.by_key("ctrl-k").map(|a| a.id), Some("open-palette"));
        assert!(km.by_key("ctrl-alt-p").is_none());
    }

    #[test]
    fn conflicts_and_invalid_keys_are_refused_without_change() {
        let mut km = KeyMap::default();
        km.set_key("open-palette", "Ctrl+Alt+P").unwrap();
        let before = km.clone();
        let err = km.set_key("go-code", "Ctrl+Alt+P").unwrap_err();
        assert!(err.contains("Open command palette"), "err was {}", err);
        assert_eq!(km, before, "a conflict must leave the map unchanged");
        let err = km.set_key("go-code", "plain").unwrap_err();
        assert!(err.contains("Ctrl or Alt"), "err was {}", err);
        assert_eq!(km, before, "an invalid key must leave the map unchanged");
        let err = km.set_key("no-such-action", "Ctrl+Alt+X").unwrap_err();
        assert!(err.contains("Unknown action"), "err was {}", err);
        let err = km.set_key("brain-away", "Ctrl+Alt+X").unwrap_err();
        assert!(err.contains("no default shortcut"), "err was {}", err);
        // A default key freed by another override can be claimed.
        km.set_key("go-code", "ctrl-k").unwrap();
        assert_eq!(km.by_key("ctrl-k").map(|a| a.id), Some("go-code"));
    }

    #[test]
    fn clear_and_reset_restore_defaults() {
        let mut km = KeyMap::default();
        km.set_key("open-palette", "ctrl-alt-p").unwrap();
        km.set_key("go-code", "ctrl-alt-c").unwrap();
        assert_eq!(km.keys.len(), 2);
        assert!(km.clear_key("open-palette"));
        assert!(!km.clear_key("open-palette"));
        assert_eq!(km.by_key("ctrl-k").map(|a| a.id), Some("open-palette"));
        assert_eq!(km.reset_all(), 1);
        assert_eq!(km.reset_all(), 0);
        assert!(km.keys.is_empty());
        assert_eq!(km.by_key("ctrl-0").map(|a| a.id), Some("go-code"));
        assert_eq!(km.rows().len(), actions::shortcut_rows().len());
    }

    #[test]
    fn takeover_round_trips_and_clear_resolves_dependent() {
        let mut km = KeyMap::default();
        km.set_key("open-palette", "Ctrl+Alt+P").unwrap();
        km.set_key("go-code", "Ctrl+K").unwrap();
        assert_eq!(km.keys.len(), 2);
        assert_eq!(km.by_key("ctrl-k").map(|a| a.id), Some("go-code"));
        let path = temp_path("takeover");
        km.save_to(&path).unwrap();
        let mut back = KeyMap::load_from(&path);
        assert_eq!(
            back.keys.get("open-palette").map(String::as_str),
            Some("ctrl-alt-p")
        );
        assert_eq!(back.keys.get("go-code").map(String::as_str), Some("ctrl-k"));
        assert_eq!(back.by_key("ctrl-k").map(|a| a.id), Some("go-code"));
        // Restoring open-palette's default ctrl-k drops go-code's takeover so
        // two actions never share one key after RESET.
        assert!(back.clear_key("open-palette"));
        assert_eq!(back.by_key("ctrl-k").map(|a| a.id), Some("open-palette"));
        assert_eq!(back.by_key("ctrl-0").map(|a| a.id), Some("go-code"));
        assert!(back.keys.is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn file_round_trip_is_0600_and_tolerates_corrupt_input() {
        let path = temp_path("roundtrip");
        let mut km = KeyMap::default();
        km.set_key("open-palette", "Ctrl+Alt+P").unwrap();
        km.save_to(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let back = KeyMap::load_from(&path);
        assert_eq!(
            back.keys.get("open-palette").map(String::as_str),
            Some("ctrl-alt-p")
        );
        assert_eq!(
            back.by_key("Ctrl+Alt+P").map(|a| a.id),
            Some("open-palette")
        );
        assert!(back.by_key("ctrl-k").is_none());
        // Corrupt and wrong-version files fall back to defaults.
        fs::write(&path, "{not json").unwrap();
        assert!(KeyMap::load_from(&path).keys.is_empty());
        fs::write(
            &path,
            "{\"version\":99,\"keys\":{\"open-palette\":\"ctrl-alt-p\"}}",
        )
        .unwrap();
        assert!(KeyMap::load_from(&path).keys.is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn sanitize_drops_unknown_invalid_default_and_conflicting_overrides() {
        let mut raw = BTreeMap::new();
        raw.insert("open-palette".into(), "Ctrl+Alt+P".into());
        raw.insert("go-code".into(), "Ctrl+Alt+P".into()); // first in registry order wins
        raw.insert("go-deck".into(), "plain".into()); // invalid
        raw.insert("go-fleet".into(), "ctrl-2".into()); // equals its default
        raw.insert("ghost-action".into(), "ctrl-alt-z".into()); // unknown
        raw.insert("show-shortcuts".into(), "Ctrl+Alt+P".into()); // conflict too
        let clean = KeyMap::sanitize(raw);
        assert_eq!(clean.len(), 1);
        // Registry order resolves conflicting overrides: go-code is checked
        // before open-palette and show-shortcuts, so it keeps the key and the
        // later conflicting overrides are dropped.
        assert_eq!(clean.get("go-code").map(String::as_str), Some("ctrl-alt-p"));
        assert!(!clean.contains_key("open-palette"));
        assert!(!clean.contains_key("show-shortcuts"));
        // Every remaining effective key is unique.
        let km = KeyMap { keys: clean };
        let mut seen = HashSet::new();
        for a in actions::actions() {
            if let Some(k) = km.effective_key(a) {
                assert!(seen.insert(k.clone()), "duplicate effective key {}", k);
            }
        }
    }
}
