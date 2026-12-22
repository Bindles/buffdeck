use super::sig::ChatSig;
use crate::config::Profile;
use crate::history::{self, ChatSummary};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

struct CachedChat {
    slot: usize,
    project: String,
    sig: ChatSig,
}

/// A live-tab summary with its graphical CHAT transcript. Kept separately from
/// the full-list snapshot so old chats do not hold every message body.
struct CachedLive {
    sig: ChatSig,
    summary: ChatSummary,
}

/// Last full-scan listing and its sorted result, so an unchanged scan can hand
/// back the same `Arc` without cloning every chat.
type ChatSnapshot = (Vec<(PathBuf, ChatSig)>, Arc<Vec<ChatSummary>>);

/// Incremental cache of parsed CLI chats. A scan walks the chat folders (cheap
/// directory reads and `stat`s), re-parses only folders whose signature changed,
/// and returns the same `Arc<Vec<ChatSummary>>` when nothing changed. The full
/// snapshot holds one brief copy of each chat (no transcript); live-tab
/// summaries with transcripts are kept in `live` for the open tabs only.
pub struct ChatCache {
    entries: HashMap<PathBuf, CachedChat>,
    /// Live-tab summaries (with transcript), only for chats that are live.
    live: HashMap<PathBuf, CachedLive>,
    snapshot: Option<ChatSnapshot>,
    /// Directory -> (signature, index) for the last full snapshot.
    snapshot_index: HashMap<PathBuf, (ChatSig, usize)>,
    /// Set when a live lookup parsed a chat that is not in the snapshot yet.
    dirty: bool,
    /// Incremented whenever the chat list or any summary changed.
    pub revision: u64,
    /// Number of `parse_chat_dir` calls made so far.
    pub parses: u64,
}

impl Default for ChatCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Cached full scan of all profiles' chat folders for callers outside the scan
/// worker (workspace index / ALL ENGINES card, peer `/workspace-index`).
/// Parses only chat folders whose files changed and hands back the same `Arc`
/// when nothing did, so polling callers do not re-parse history every few seconds.
pub fn scan_history_cached(profiles: &[Profile]) -> Arc<Vec<ChatSummary>> {
    static SHARED: OnceLock<Mutex<ChatCache>> = OnceLock::new();
    let cache = SHARED.get_or_init(|| Mutex::new(ChatCache::new()));
    let mut g = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    g.scan_arc(profiles)
}

impl ChatCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            live: HashMap::new(),
            snapshot: None,
            snapshot_index: HashMap::new(),
            dirty: false,
            revision: 0,
            parses: 0,
        }
    }

    /// Full scan of all profiles' chat folders. Only changed folders are parsed.
    pub fn scan_arc(&mut self, profiles: &[Profile]) -> Arc<Vec<ChatSummary>> {
        let mut found: Vec<(PathBuf, usize, String)> = Vec::new();
        for p in profiles {
            let projects = p.config_dir.join("projects");
            let Ok(rd) = fs::read_dir(&projects) else {
                continue;
            };
            for proj in rd.flatten() {
                let chats_dir = proj.path().join("chats");
                let Ok(rd2) = fs::read_dir(&chats_dir) else {
                    continue;
                };
                let project = proj.file_name().to_string_lossy().to_string();
                for cd in rd2.flatten() {
                    found.push((cd.path(), p.slot, project.clone()));
                }
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut sigs: Vec<(PathBuf, ChatSig)> = Vec::with_capacity(found.len());
        let mut present: HashSet<PathBuf> = HashSet::with_capacity(found.len());
        let mut fresh: HashMap<PathBuf, Option<ChatSummary>> = HashMap::new();
        let mut changed = false;
        for (dir, slot, project) in &found {
            let sig = ChatSig::of(dir);
            let cached_ok = self
                .entries
                .get(dir)
                .map(|e| e.slot == *slot && e.project == *project && e.sig == sig)
                .unwrap_or(false);
            if !cached_ok {
                let summary = history::parse_chat_dir_brief(*slot, project, dir);
                self.parses += 1;
                fresh.insert(dir.clone(), summary);
                self.live.remove(dir);
                self.entries.insert(
                    dir.clone(),
                    CachedChat {
                        slot: *slot,
                        project: project.clone(),
                        sig,
                    },
                );
                changed = true;
            }
            sigs.push((dir.clone(), sig));
            present.insert(dir.clone());
        }
        let before = self.entries.len();
        self.entries.retain(|k, _| present.contains(k));
        self.live.retain(|k, _| present.contains(k));
        if self.entries.len() != before {
            changed = true;
        }
        if !changed
            && !self.dirty
            && let Some((last_sigs, arc)) = &self.snapshot
            && *last_sigs == sigs
        {
            return arc.clone();
        }
        // Rebuild the snapshot from fresh brief parses, live summaries (with
        // the transcript dropped), or the old snapshot for unchanged chats.
        let old_arc = self.snapshot.as_ref().map(|(_, arc)| arc.clone());
        let mut out: Vec<ChatSummary> = Vec::with_capacity(self.entries.len());
        for (dir, e) in &self.entries {
            let summary = if let Some(fresh_summary) = fresh.remove(dir) {
                match fresh_summary {
                    Some(s) => s,
                    None => continue,
                }
            } else if let Some(live) = self.live.get(dir).filter(|l| l.sig == e.sig) {
                let mut s = live.summary.clone();
                s.transcript.clear();
                s.transcript.shrink_to_fit();
                s
            } else if let Some((sig, idx)) = self.snapshot_index.get(dir)
                && *sig == e.sig
                && let Some(old) = old_arc.as_ref().and_then(|a| a.get(*idx))
            {
                old.clone()
            } else {
                let summary = history::parse_chat_dir_brief(e.slot, &e.project, dir);
                self.parses += 1;
                match summary {
                    Some(s) => s,
                    None => continue,
                }
            };
            out.push(summary);
        }
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then(b.created_at.cmp(&a.created_at))
        });
        let mut sorted_index: HashMap<PathBuf, (ChatSig, usize)> =
            HashMap::with_capacity(out.len());
        for (i, c) in out.iter().enumerate() {
            if let Some(e) = self.entries.get(&c.dir) {
                sorted_index.insert(c.dir.clone(), (e.sig, i));
            }
        }
        let arc = Arc::new(out);
        self.snapshot_index = sorted_index;
        self.revision += 1;
        self.dirty = false;
        self.snapshot = Some((sigs, arc.clone()));
        arc
    }

    fn entry_summary(
        &mut self,
        slot: usize,
        project: &str,
        dir: &Path,
        sig: ChatSig,
    ) -> Option<ChatSummary> {
        let cached_ok = self
            .entries
            .get(dir)
            .map(|e| e.slot == slot && e.project == project && e.sig == sig)
            .unwrap_or(false);
        if cached_ok {
            if let Some(live) = self.live.get(dir)
                && live.sig == sig
            {
                return Some(live.summary.clone());
            }
            // The full-list snapshot has no transcript; parse once with it
            // for the live CHAT view and keep it out of the snapshot.
            let summary = history::parse_chat_dir(slot, project, dir)?;
            self.parses += 1;
            self.live.insert(
                dir.to_path_buf(),
                CachedLive {
                    sig,
                    summary: summary.clone(),
                },
            );
            return Some(summary);
        }
        let summary = history::parse_chat_dir(slot, project, dir)?;
        self.parses += 1;
        self.entries.insert(
            dir.to_path_buf(),
            CachedChat {
                slot,
                project: project.to_string(),
                sig,
            },
        );
        self.live.insert(
            dir.to_path_buf(),
            CachedLive {
                sig,
                summary: summary.clone(),
            },
        );
        // The in-memory full-list snapshot does not have this chat yet; rebuild
        // it on the next full scan.
        self.dirty = true;
        Some(summary)
    }

    /// Most recently updated chat of `profile` at or after `since_ms`. With
    /// `pid`, only chats whose log belongs to that CLI process are considered.
    /// Only chats changed since the last look are parsed again.
    pub fn live_chat(
        &mut self,
        profile: &Profile,
        pid: Option<u32>,
        since_ms: i64,
    ) -> Option<ChatSummary> {
        let projects = profile.config_dir.join("projects");
        let rd = fs::read_dir(&projects).ok()?;
        let mut best: Option<ChatSummary> = None;
        for proj in rd.flatten() {
            let chats_dir = proj.path().join("chats");
            let Ok(rd2) = fs::read_dir(&chats_dir) else {
                continue;
            };
            let project = proj.file_name().to_string_lossy().to_string();
            for cd in rd2.flatten() {
                let dir = cd.path();
                let sig = ChatSig::of(&dir);
                if sig.recent_ms() < since_ms {
                    continue;
                }
                if let Some(pid) = pid
                    && !history::log_has_pid(&dir.join("log.jsonl"), pid)
                {
                    continue;
                }
                if let Some(c) = self.entry_summary(profile.slot, &project, &dir, sig)
                    && best
                        .as_ref()
                        .map(|b| c.updated_at > b.updated_at)
                        .unwrap_or(true)
                {
                    best = Some(c);
                }
            }
        }
        best
    }
}
