//! Opt-in prompt queue per chat tab, modeled on the Freebuff Desktop queue.
//!
//! Prompts wait in order and are typed into the terminal one at a time, only
//! after the previous turn has finished. Every queued prompt can be edited,
//! moved, deleted, or spelling-fixed; a fix keeps the exact earlier text so
//! UNDO is free and local.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::Path;

pub const MAX_QUEUE_ITEMS: usize = 20;
pub const MAX_PROMPT_CHARS: usize = 8000;
pub const QUEUE_FILE: &str = "prompt_queue.json";
/// File format version for `prompt_queue.json`.
pub const QUEUE_FILE_VERSION: u32 = 1;
/// Removed prompts kept so a cleared, deleted, or closed queue can be restored.
pub const RECOVERY_FILE: &str = "prompt_queue_recovery.json";
/// File format version for `prompt_queue_recovery.json`.
pub const RECOVERY_FILE_VERSION: u32 = 1;
/// Maximum number of removed prompts kept in the recovery list.
pub const MAX_RECOVERY_ITEMS: usize = 100;
/// How long a sent prompt with no visible working state waits before the next
/// queued prompt may go (a very fast turn can finish before the UI sees work).
pub const QUEUE_FAST_TURN_MS: i64 = 2200;
/// Stable idle time after a turn ends before the next queued prompt is typed.
/// This avoids overlapping prompts when the working flag flickers between steps.
pub const QUEUE_IDLE_SETTLE_MS: i64 = 200;

/// One held prompt. `undo` keeps the exact text from before the last local
/// spelling fix, so reversing it never needs a model or an API call.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct QueuedPrompt {
    pub id: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
}

/// One prompt that left a queue without being sent. The recovery list keeps
/// these in `<buffdeck_home>/prompt_queue_recovery.json` so CLEAR, DELETE,
/// STOP, or closing a tab never destroys prompt text for good.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemovedPrompt {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
    /// Unix milliseconds when the prompt left the queue.
    #[serde(default)]
    pub removed_at: i64,
    /// Chat tab name at removal time (for example `a1 chat 2`).
    #[serde(default)]
    pub tab: String,
    /// Short reason: `cleared`, `deleted`, or `tab closed`.
    #[serde(default)]
    pub reason: String,
    /// Prompts removed by one action share a batch number.
    #[serde(default)]
    pub batch: u64,
}

/// Build recovery rows for prompts removed together, in queue order.
pub fn recovery_entries(
    removed: &[QueuedPrompt],
    tab: &str,
    reason: &str,
    now: i64,
    batch: u64,
) -> Vec<RemovedPrompt> {
    removed
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .map(|item| RemovedPrompt {
            text: item.text.clone(),
            undo: item.undo.clone(),
            removed_at: now,
            tab: tab.to_string(),
            reason: reason.to_string(),
            batch,
        })
        .collect()
}

/// Runtime wait marker for the prompt that was just typed into the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnWait {
    pub sent_at: i64,
    /// True once the tab was seen working. If a turn finishes before the UI
    /// sees it work, `QUEUE_FAST_TURN_MS` acts as a short settle time.
    pub seen_working: bool,
    /// First moment the tab looked idle after work was seen; cleared if the
    /// working flag comes back.
    pub idle_since: Option<i64>,
}

/// Per-tab queue state. `items` and `paused` are saved; `next_id` and
/// `inflight` are runtime-only.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PromptQueue {
    pub items: Vec<QueuedPrompt>,
    pub paused: bool,
    #[serde(skip)]
    pub next_id: u64,
    #[serde(skip)]
    pub inflight: Option<TurnWait>,
}

impl Default for PromptQueue {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            paused: false,
            next_id: 1,
            inflight: None,
        }
    }
}

impl PromptQueue {
    pub fn normalize(&mut self) {
        if self.items.len() > MAX_QUEUE_ITEMS {
            self.items.truncate(MAX_QUEUE_ITEMS);
        }
        for item in &mut self.items {
            if item.text.chars().count() > MAX_PROMPT_CHARS {
                item.text = item.text.chars().take(MAX_PROMPT_CHARS).collect();
            }
            item.text = item.text.trim().to_string();
        }
        self.items.retain(|item| !item.text.is_empty());
        let mut used: Vec<u64> = Vec::new();
        let mut next = self
            .items
            .iter()
            .map(|i| i.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .max(1);
        for item in &mut self.items {
            if item.id == 0 || used.contains(&item.id) {
                item.id = next;
                next = next.saturating_add(1);
            }
            used.push(item.id);
        }
        self.next_id = next.max(self.next_id.max(1));
    }

    fn clean_text(text: &str) -> Result<String, String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err("Type a prompt first.".into());
        }
        let chars = clean.chars().count();
        if chars > MAX_PROMPT_CHARS {
            return Err(format!(
                "Prompt is too long ({} chars; the limit is {}).",
                chars, MAX_PROMPT_CHARS
            ));
        }
        if clean.contains('\n') || clean.contains('\r') {
            let one = clean.split_whitespace().collect::<Vec<_>>().join(" ");
            return Self::clean_text(&one);
        }
        Ok(clean.to_string())
    }

    /// Add a prompt at the end of the queue. Returns its stable id.
    pub fn add(&mut self, text: &str) -> Result<u64, String> {
        let text = Self::clean_text(text)?;
        if self.items.len() >= MAX_QUEUE_ITEMS {
            return Err(format!(
                "The queue is full ({} prompts). Send, delete, or wait for one first.",
                MAX_QUEUE_ITEMS
            ));
        }
        let id = self.next_id.max(1);
        self.next_id = id.saturating_add(1);
        self.items.push(QueuedPrompt {
            id,
            text,
            undo: None,
        });
        Ok(id)
    }

    pub fn get(&self, id: u64) -> Option<&QueuedPrompt> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn position(&self, id: u64) -> Option<usize> {
        self.items.iter().position(|i| i.id == id)
    }

    /// Replace a prompt and set (or clear) its free-undo snapshot.
    pub fn edit_with_undo(
        &mut self,
        id: u64,
        text: &str,
        undo: Option<String>,
    ) -> Result<(), String> {
        let text = Self::clean_text(text)?;
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return Err("That queued prompt already left the queue.".into());
        };
        item.text = text;
        // Keep the exact earlier text (no trimming) so UNDO is byte-for-byte
        // faithful, including leading or trailing spaces.
        item.undo = undo.filter(|u| !u.trim().is_empty());
        Ok(())
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        before != self.items.len()
    }

    /// Move a prompt to a clamped index. Returns true when the order changed.
    pub fn move_to(&mut self, id: u64, to: usize) -> bool {
        let Some(from) = self.position(id) else {
            return false;
        };
        if self.items.is_empty() {
            return false;
        }
        let to = to.min(self.items.len() - 1);
        if to == from {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        true
    }

    pub fn move_by(&mut self, id: u64, delta: isize) -> bool {
        let Some(from) = self.position(id) else {
            return false;
        };
        let to = from as isize + delta;
        if to < 0 || to as usize >= self.items.len() {
            return false;
        }
        self.move_to(id, to as usize)
    }

    /// Delete every prompt. The current in-flight turn still holds the queue
    /// until it ends, so a newly added prompt cannot overlap it.
    pub fn clear(&mut self) -> Vec<QueuedPrompt> {
        std::mem::take(&mut self.items)
    }

    pub fn toggle_paused(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }

    /// Run the local spelling fix on one prompt. Returns the number of fixes.
    pub fn fix_item(&mut self, id: u64) -> Option<usize> {
        let item = self.items.iter_mut().find(|i| i.id == id)?;
        let fix = crate::spellfix::fix(&item.text);
        if fix.changes == 0 {
            return None;
        }
        item.undo = Some(item.text.clone());
        item.text = fix.text;
        Some(fix.changes)
    }

    /// Run the local spelling fix on every queued prompt. Returns total fixes.
    pub fn fix_all(&mut self) -> usize {
        self.items
            .iter_mut()
            .map(|item| {
                let fix = crate::spellfix::fix(&item.text);
                if fix.changes > 0 {
                    item.undo = Some(item.text.clone());
                    item.text = fix.text;
                }
                fix.changes
            })
            .sum()
    }

    /// Restore the exact text saved by the last spelling fix. Free and local.
    pub fn undo_item(&mut self, id: u64) -> bool {
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return false;
        };
        let Some(prev) = item.undo.take() else {
            return false;
        };
        item.text = prev;
        true
    }

    /// Undo the last spelling fix on every item that has one.
    pub fn undo_all(&mut self) -> usize {
        let mut count = 0;
        for item in &mut self.items {
            if let Some(prev) = item.undo.take() {
                item.text = prev;
                count += 1;
            }
        }
        count
    }

    /// Take the head prompt and mark the tab busy with its turn.
    pub fn take_head(&mut self, now: i64) -> Option<QueuedPrompt> {
        if self.items.is_empty() {
            return None;
        }
        let item = self.items.remove(0);
        self.inflight = Some(TurnWait {
            sent_at: now,
            seen_working: false,
            idle_since: None,
        });
        Some(item)
    }

    /// Update the in-flight marker and say whether the tab is free for the
    /// next queued prompt. `working` is the tab's current working state.
    pub fn turn_ready(&mut self, working: bool, now: i64) -> bool {
        if let Some(wait) = self.inflight.as_mut() {
            if working {
                wait.seen_working = true;
                wait.idle_since = None;
                return false;
            }
            if wait.seen_working {
                let since = *wait.idle_since.get_or_insert(now);
                if now - since < QUEUE_IDLE_SETTLE_MS {
                    return false;
                }
                self.inflight = None;
            } else if now - wait.sent_at < QUEUE_FAST_TURN_MS {
                return false;
            } else {
                self.inflight = None;
            }
        }
        !working
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// True while the brain must not type into this tab: a queued prompt is
    /// in flight, or ready (unpaused) queued prompts have not drained yet.
    pub fn blocks_brain(&self) -> bool {
        self.inflight.is_some() || (!self.paused && !self.items.is_empty())
    }
}

#[derive(Serialize, Deserialize)]
struct RecoveryFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    items: Vec<RemovedPrompt>,
}

/// Load removed prompts (newest first). A missing or broken file gives an
/// empty list; a newer-format file is left alone.
pub fn load_recovery(path: &Path) -> Vec<RemovedPrompt> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(file) = serde_json::from_str::<RecoveryFile>(&raw) else {
        return Vec::new();
    };
    if file.version > RECOVERY_FILE_VERSION {
        return Vec::new();
    }
    let mut items = file.items;
    items.retain(|item| !item.text.trim().is_empty());
    items.truncate(MAX_RECOVERY_ITEMS);
    items
}

/// True when the file on disk declares a format version newer than this
/// build. Only the version number is read, so an incompatible future schema
/// (missing or changed fields) is still protected from overwrite or delete.
fn file_version_is_newer(path: &Path, current: u32) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    value
        .get("version")
        .and_then(|v| v.as_u64())
        .is_some_and(|v| v > current as u64)
}

fn recovery_file_is_newer(path: &Path) -> bool {
    file_version_is_newer(path, RECOVERY_FILE_VERSION)
}

/// Save removed prompts atomically. An empty list removes the file.
pub fn save_recovery(path: &Path, items: &[RemovedPrompt]) -> io::Result<()> {
    if recovery_file_is_newer(path) {
        return Ok(());
    }
    let kept: Vec<RemovedPrompt> = items
        .iter()
        .filter(|item| !item.text.trim().is_empty())
        .take(MAX_RECOVERY_ITEMS)
        .cloned()
        .collect();
    if kept.is_empty() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        return Ok(());
    }
    let file = RecoveryFile {
        version: RECOVERY_FILE_VERSION,
        items: kept,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string_pretty(&file).unwrap_or_default(),
    )?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct QueueFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    queues: Vec<StoredTab>,
}

#[derive(Serialize, Deserialize)]
struct StoredTab {
    tab: usize,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    items: Vec<QueuedPrompt>,
}

/// Load per-tab queues from `path`. A missing or broken file gives empty queues.
pub fn load(path: &Path, tabs: usize) -> Vec<PromptQueue> {
    let mut out: Vec<PromptQueue> = (0..tabs).map(|_| PromptQueue::default()).collect();
    let Ok(raw) = fs::read_to_string(path) else {
        return out;
    };
    let Ok(mut file) = serde_json::from_str::<QueueFile>(&raw) else {
        return out;
    };
    // A file from a newer BuffDeck could use fields this build does not know;
    // leave it alone instead of overwriting it with v1 data later.
    if file.version > QUEUE_FILE_VERSION {
        return out;
    }
    file.queues.sort_by_key(|q| q.tab);
    for stored in file.queues {
        if stored.tab >= tabs {
            continue;
        }
        let q = &mut out[stored.tab];
        q.paused = stored.paused;
        q.items = stored.items;
        q.normalize();
    }
    out
}

fn queue_file_is_newer(path: &Path) -> bool {
    file_version_is_newer(path, QUEUE_FILE_VERSION)
}

/// Save non-empty queues atomically to `path`.
pub fn save(path: &Path, queues: &[PromptQueue]) -> io::Result<()> {
    if queue_file_is_newer(path) {
        return Ok(());
    }
    let stored: Vec<StoredTab> = queues
        .iter()
        .enumerate()
        .filter(|(_, q)| !q.items.is_empty() || q.paused)
        .map(|(tab, q)| StoredTab {
            tab,
            paused: q.paused,
            items: q.items.clone(),
        })
        .collect();
    if stored.is_empty() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        return Ok(());
    }
    let file = QueueFile {
        version: QUEUE_FILE_VERSION,
        queues: stored,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string_pretty(&file).unwrap_or_default(),
    )?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_file(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "bd_queue_{}_{}_{}.json",
            name,
            std::process::id(),
            crate::util::now_ms()
        ))
    }

    #[test]
    fn add_edit_move_delete_and_limits() {
        let mut q = PromptQueue::default();
        let a = q.add("first prompt").unwrap();
        let b = q.add("  second prompt  ").unwrap();
        let c = q.add("third prompt").unwrap();
        assert_eq!(q.items.len(), 3);
        assert_eq!(q.items[1].text, "second prompt");
        assert!(q.add("   ").is_err());
        assert!(
            q.edit_with_undo(b, "changed", Some("  old  ".into()))
                .is_ok()
        );
        assert_eq!(q.get(b).unwrap().text, "changed");
        assert_eq!(q.get(b).unwrap().undo.as_deref(), Some("  old  "));
        assert!(q.edit_with_undo(b, "manual", None).is_ok());
        assert!(q.get(b).unwrap().undo.is_none());
        assert!(q.edit_with_undo(999, "nope", None).is_err());
        assert!(q.edit_with_undo(b, "changed", Some("   ".into())).is_ok());
        assert!(q.get(b).unwrap().undo.is_none());
        assert!(q.move_by(c, -2));
        assert_eq!(q.items[0].id, c);
        assert!(!q.move_by(c, -1));
        assert!(q.move_by(a, 1));
        assert_eq!(q.items[2].id, a);
        assert!(q.move_to(b, 0));
        assert_eq!(q.items[0].id, b);
        assert!(q.remove(a));
        assert!(!q.remove(a));
        assert_eq!(q.items.len(), 2);
        let mut full = PromptQueue::default();
        for i in 0..MAX_QUEUE_ITEMS {
            full.add(&format!("p{}", i)).unwrap();
        }
        assert!(full.add("overflow").unwrap_err().contains("full"));
        assert!(q.add(&"x".repeat(MAX_PROMPT_CHARS + 1)).is_err());
        assert!(q.add("line one\nline two").unwrap() > 0);
        assert_eq!(q.items.last().unwrap().text, "line one line two");
    }

    #[test]
    fn spelling_fix_is_local_and_undo_restores_exact_text() {
        let mut q = PromptQueue::default();
        let id = q.add("fix teh quueue adn spellign").unwrap();
        let original = q.get(id).unwrap().text.clone();
        let changes = q.fix_item(id).unwrap();
        assert_eq!(changes, 4);
        assert_eq!(q.get(id).unwrap().text, "fix the queue and spelling");
        assert_eq!(q.get(id).unwrap().undo.as_deref(), Some(original.as_str()));
        // A second fix does nothing and keeps the original undo snapshot.
        assert!(q.fix_item(id).is_none());
        assert!(q.undo_item(id));
        assert_eq!(q.get(id).unwrap().text, original);
        assert!(q.get(id).unwrap().undo.is_none());
        assert!(!q.undo_item(id));
    }

    #[test]
    fn fix_all_and_undo_all() {
        let mut q = PromptQueue::default();
        let a = q.add("teh first").unwrap();
        let b = q.add("clean prompt").unwrap();
        let c = q.add("spellign two").unwrap();
        assert_eq!(q.fix_all(), 2);
        assert_eq!(q.get(a).unwrap().text, "the first");
        assert_eq!(q.get(c).unwrap().text, "spelling two");
        assert!(q.get(b).unwrap().undo.is_none());
        assert_eq!(q.undo_all(), 2);
        assert_eq!(q.get(a).unwrap().text, "teh first");
        assert_eq!(q.get(c).unwrap().text, "spellign two");
        assert_eq!(q.undo_all(), 0);
    }

    #[test]
    fn turn_wait_requires_current_turn_to_finish() {
        let mut q = PromptQueue::default();
        q.add("one").unwrap();
        q.add("two").unwrap();
        assert!(q.turn_ready(false, 1000));
        let first = q.take_head(1000).unwrap();
        assert_eq!(first.text, "one");
        // Right after typing, the tab may not show working yet; wait.
        assert!(!q.turn_ready(false, 1100));
        // Once the tab is seen working, wait until it goes idle.
        assert!(!q.turn_ready(true, 1200));
        assert!(!q.turn_ready(true, 5000));
        // Idle after seen working must stay idle for the short settle time,
        // and the marker clears once.
        assert!(!q.turn_ready(false, 8000));
        assert!(!q.turn_ready(false, 8000 + QUEUE_IDLE_SETTLE_MS - 50));
        // A working flicker resets the idle settle timer.
        assert!(!q.turn_ready(true, 8200));
        assert!(!q.turn_ready(false, 8300));
        assert!(q.turn_ready(false, 8300 + QUEUE_IDLE_SETTLE_MS));
        assert!(q.turn_ready(false, 9000));
        // A very fast turn that never shows working settles after the grace.
        let _ = q.take_head(9000).unwrap();
        assert!(!q.turn_ready(false, 9500));
        assert!(q.turn_ready(false, 9000 + QUEUE_FAST_TURN_MS));
        // Working tab with no in-flight prompt still holds the queue.
        assert!(!q.turn_ready(true, 12000));
    }

    #[test]
    fn pause_toggle_and_clear_keep_inflight() {
        let mut q = PromptQueue::default();
        q.add("one").unwrap();
        q.take_head(1);
        assert!(!q.paused);
        assert!(q.toggle_paused());
        assert!(q.paused);
        assert!(!q.toggle_paused());
        q.clear();
        assert!(q.is_empty());
        assert!(q.inflight.is_some());
        assert!(!q.turn_ready(false, 2));
    }

    #[test]
    fn save_and_load_round_trip() {
        let path = tmp_file("roundtrip");
        let mut queues = vec![PromptQueue::default(); 3];
        queues[1].paused = true;
        let id = queues[1].add("fix teh queue").unwrap();
        queues[1].fix_item(id);
        queues[2].add("only saved when non-empty").unwrap();
        save(&path, &queues).unwrap();
        let loaded = load(&path, 3);
        assert!(loaded[0].items.is_empty());
        assert!(loaded[1].paused);
        assert_eq!(loaded[1].items.len(), 1);
        assert_eq!(loaded[1].items[0].text, "fix the queue");
        assert_eq!(loaded[1].items[0].undo.as_deref(), Some("fix teh queue"));
        assert_eq!(loaded[2].items[0].text, "only saved when non-empty");
        assert!(loaded[1].next_id > loaded[1].items[0].id);
        assert!(loaded[0].inflight.is_none());
        // Saving empty queues removes the file.
        save(&path, &vec![PromptQueue::default(); 3]).unwrap();
        assert!(!path.exists());
        // A broken file is ignored safely.
        fs::write(&path, "{not json").unwrap();
        let loaded = load(&path, 3);
        assert!(loaded.iter().all(|q| q.is_empty()));
        // A future-version file is ignored, not loaded and later overwritten
        // with v1 fields.
        fs::write(
            &path,
            r#"{"version": 99, "queues":[{"tab":0,"paused":true,"items":[{"id":1,"text":"newer"}]}]}"#,
        )
        .unwrap();
        let loaded = load(&path, 3);
        assert!(loaded.iter().all(|q| q.is_empty() && !q.paused));
        // Saving must also leave the newer file intact, even an empty save.
        let future = r#"{"version": 99, "queues":[{"tab":0,"paused":true,"items":[{"id":1,"text":"newer"}]}]}"#;
        let mut q = vec![PromptQueue::default(); 3];
        q[0].add("older data").unwrap();
        save(&path, &q).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future);
        save(&path, &vec![PromptQueue::default(); 3]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future);
        // An incompatible future schema (changed or missing fields) is kept too.
        let future_bad =
            r#"{"version": 99, "queues":[{"tab":0,"new_shape":{"x":1}}],"extra":true}"#;
        fs::write(&path, future_bad).unwrap();
        save(&path, &q).unwrap();
        save(&path, &vec![PromptQueue::default(); 3]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future_bad);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn recovery_save_load_and_limits() {
        let path = tmp_file("recovery");
        let mut q = PromptQueue::default();
        let a = q.add("first lost prompt").unwrap();
        let b = q.add("fix teh second").unwrap();
        q.fix_item(b);
        let entries = recovery_entries(&q.items, "a1 chat 2", "cleared", 1234, 7);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].text, "first lost prompt");
        assert_eq!(entries[1].text, "fix the second");
        assert_eq!(entries[1].undo.as_deref(), Some("fix teh second"));
        assert_eq!(entries[0].tab, "a1 chat 2");
        assert_eq!(entries[0].reason, "cleared");
        assert_eq!(entries[0].batch, 7);
        assert_eq!(entries[0].removed_at, 1234);
        assert_eq!(a, q.items[0].id);
        // Newest first, as the app stores them.
        let stored = vec![entries[1].clone(), entries[0].clone()];
        save_recovery(&path, &stored).unwrap();
        let loaded = load_recovery(&path);
        assert_eq!(loaded, stored);
        // Future-format recovery data is never overwritten or deleted.
        let future = r#"{"version": 99, "items":[{"text":"newer"}]}"#;
        fs::write(&path, future).unwrap();
        save_recovery(&path, &stored).unwrap();
        save_recovery(&path, &[]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future);
        save_recovery(&path, &[]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future);
        let future_bad = r#"{"version": 99, "items":[{"text":123}], "new_field":true}"#;
        fs::write(&path, future_bad).unwrap();
        save_recovery(&path, &stored).unwrap();
        save_recovery(&path, &[]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), future_bad);
        let _ = fs::remove_file(&path);
        save_recovery(&path, &stored).unwrap();
        // Empty and blank-only lists remove the file.
        save_recovery(&path, &[]).unwrap();
        assert!(!path.exists());
        // A broken file is ignored safely.
        fs::write(&path, "{not json").unwrap();
        assert!(load_recovery(&path).is_empty());
        // A future-format file is ignored instead of being overwritten.
        fs::write(&path, r#"{"version": 99, "items":[{"text":"newer"}]}"#).unwrap();
        assert!(load_recovery(&path).is_empty());
        let _ = fs::remove_file(&path);
        // The list keeps at most MAX_RECOVERY_ITEMS rows.
        let many: Vec<RemovedPrompt> = (0..MAX_RECOVERY_ITEMS + 5)
            .map(|i| RemovedPrompt {
                text: format!("p{}", i),
                undo: None,
                removed_at: i as i64,
                tab: "a1".into(),
                reason: "deleted".into(),
                batch: i as u64 + 1,
            })
            .collect();
        save_recovery(&path, &many).unwrap();
        let loaded = load_recovery(&path);
        assert_eq!(loaded.len(), MAX_RECOVERY_ITEMS);
        assert_eq!(loaded[0].text, "p0");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn blocks_brain_while_inflight_or_ready_items() {
        let mut q = PromptQueue::default();
        assert!(!q.blocks_brain());
        q.add("one").unwrap();
        assert!(q.blocks_brain());
        q.paused = true;
        assert!(!q.blocks_brain());
        q.paused = false;
        q.take_head(1);
        assert!(q.blocks_brain());
        q.paused = true;
        assert!(q.blocks_brain());
    }

    #[test]
    fn assist_prompts_removed_together_restore_as_one_batch() {
        // The brain's AI ASSIST adds its shaped prompts one by one through
        // `add`; there is no special batch marker on the queue items. When
        // the user clears or closes the tab, the removed prompts still share
        // one recovery batch and keep their queue order.
        let mut q = PromptQueue::default();
        let draft = "plan the release";
        q.add("Plan the release steps").unwrap();
        q.add("List release risks").unwrap();
        q.add("Write the release checklist").unwrap();
        // Assist items have no undo snapshot of their own.
        assert!(q.items.iter().all(|i| i.undo.is_none()));
        let removed = q.clear();
        assert!(q.items.is_empty());
        let entries = recovery_entries(&removed, "a1", "cleared", 1_700_000_000_000, 42);
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|e| e.batch == 42));
        assert!(entries.iter().all(|e| e.reason == "cleared"));
        assert!(entries.iter().all(|e| e.tab == "a1"));
        assert!(entries.iter().all(|e| e.undo.is_none()));
        assert_eq!(entries[0].text, "Plan the release steps");
        assert_eq!(entries[2].text, "Write the release checklist");
        // A blank draft is refused before assist is requested.
        assert!(q.add(draft.trim()).is_ok());
        assert!(q.add("   ").is_err());
    }

    #[test]
    fn assist_items_have_no_free_undo_until_a_spelling_fix() {
        // UNDO is only a spelling-fix snapshot. Undo does nothing for plain
        // assist prompts until a local fix stores the earlier text; after
        // UNDO the fix snapshot is gone and a second UNDO does nothing.
        let mut q = PromptQueue::default();
        let a = q.add("fix teh queue").unwrap();
        let b = q.add("plain assist prompt").unwrap();
        assert!(!q.undo_item(a));
        assert_eq!(q.undo_all(), 0);
        assert!(q.fix_item(a).is_some());
        assert_eq!(q.get(a).unwrap().text, "fix the queue");
        assert_eq!(q.get(a).unwrap().undo.as_deref(), Some("fix teh queue"));
        assert!(q.get(b).unwrap().undo.is_none());
        // undo_all is a group undo for every item that has a fix snapshot.
        assert_eq!(q.undo_all(), 1);
        assert_eq!(q.get(a).unwrap().text, "fix teh queue");
        assert_eq!(q.undo_all(), 0);
        // A removed fix keeps its undo snapshot in the recovery row.
        assert!(q.fix_item(a).is_some());
        let removed = q.clear();
        let entries = recovery_entries(&removed, "a1", "cleared", 1, 7);
        assert_eq!(entries[0].undo.as_deref(), Some("fix teh queue"));
        assert!(entries[1].undo.is_none());
    }

    // Note: queue.rs has no signed-in account state. The "can AI ASSIST run"
    // check lives in the UI (views_deck.rs `can_assist`: no edit open and a
    // non-empty draft) and in brain.rs (brain must be enabled and signed in).
}
