//! Background scan engine for history and desktop data.
//!
//! The UI thread never reads chat folders or SQLite databases. It sends scan
//! requests to one worker thread and swaps `Arc` values when a newer result is
//! ready. Chat folders are re-parsed only when one of their files changed, and a
//! desktop project database is opened again only when its file (or `-wal` file)
//! changed.

use crate::config::{MAX_CHAT_TABS, Profile, tab_account};
use crate::desktop::{self, DesktopCache, DesktopData};
use crate::history::{self, ChatSummary, HiddenChat};
use crate::stats::{self, StatsSummary};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::UNIX_EPOCH;

/// File signature: modification time (ns) and length. `(0, 0)` when missing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileSig {
    pub mtime_ns: i64,
    pub len: u64,
}

impl FileSig {
    pub fn of(path: &Path) -> FileSig {
        match fs::metadata(path) {
            Ok(m) => FileSig {
                mtime_ns: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_nanos() as i64)
                    .unwrap_or(0),
                len: m.len(),
            },
            Err(_) => FileSig::default(),
        }
    }

    pub fn mtime_ms(&self) -> i64 {
        self.mtime_ns / 1_000_000
    }
}

/// Signature of one chat folder: every file `parse_chat_dir` reads, plus the
/// folder itself (its mtime is part of `updated_at` and the fallback `created_at`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatSig {
    pub dir: FileSig,
    pub messages: FileSig,
    pub log: FileSig,
    pub meta: FileSig,
    pub title: FileSig,
    pub run_state: FileSig,
}

impl ChatSig {
    pub fn of(dir: &Path) -> ChatSig {
        ChatSig {
            dir: FileSig::of(dir),
            messages: FileSig::of(&dir.join("chat-messages.json")),
            log: FileSig::of(&dir.join("log.jsonl")),
            meta: FileSig::of(&dir.join("chat-meta.json")),
            title: FileSig::of(&dir.join("chat-title.txt")),
            run_state: FileSig::of(&dir.join("run-state.json")),
        }
    }

    /// Newest modification (ms) of the folder and every file that can move
    /// `updated_at` (messages, log, meta, title, run-state). Used to skip old
    /// chats during a live-tab lookup before opening any file.
    fn recent_ms(&self) -> i64 {
        self.dir
            .mtime_ms()
            .max(self.messages.mtime_ms())
            .max(self.log.mtime_ms())
            .max(self.meta.mtime_ms())
            .max(self.title.mtime_ms())
            .max(self.run_state.mtime_ms())
    }
}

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

/// One live-tab chat refresh request.
#[derive(Clone, Debug)]
pub struct LiveQuery {
    pub slot: usize,
    pub pid: Option<u32>,
    pub since_ms: i64,
    pub started_at: i64,
    /// Incremented by the caller for every request so a stale result is ignored.
    pub ticket: u64,
}

/// Work for the scan worker: a full history + desktop scan and/or live lookups.
#[derive(Clone, Debug)]
pub struct ScanRequest {
    pub profiles: Vec<Profile>,
    pub full: bool,
    pub live: Vec<LiveQuery>,
    /// Live incognito tabs: their chats stay out of the visible list, the stats,
    /// and the live-chat results.
    pub hidden: Vec<HiddenChat>,
}

/// Result of one worker pass; the UI thread only swaps `Arc` values.
pub struct ScanOutput {
    pub generation: u64,
    pub chats: Arc<Vec<ChatSummary>>,
    pub desktop: Arc<DesktopData>,
    pub stats: Arc<StatsSummary>,
    pub live_chats: [Option<ChatSummary>; MAX_CHAT_TABS],
    /// `(ticket, session started_at)` per chat tab; `(0, 0)` when no query for it.
    pub live_done: [(u64, i64); MAX_CHAT_TABS],
    /// Chat list revision; changes when any chat was added, removed or changed.
    pub chats_rev: u64,
    /// Desktop data revision; changes when the desktop scan output changed.
    pub desktop_rev: u64,
}

struct Pending {
    req: Option<ScanRequest>,
}

/// Owns the background scan thread and the latest result.
pub struct ScanEngine {
    pending: Arc<(Mutex<Pending>, Condvar)>,
    result: Arc<Mutex<Option<Arc<ScanOutput>>>>,
    last_gen: AtomicU64,
    stop: Arc<AtomicBool>,
    handle: Mutex<Option<thread::JoinHandle<()>>>,
}

impl ScanEngine {
    pub fn start() -> Self {
        let pending = Arc::new((Mutex::new(Pending { req: None }), Condvar::new()));
        let result: Arc<Mutex<Option<Arc<ScanOutput>>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let p = pending.clone();
        let r = result.clone();
        let s = stop.clone();
        let handle = thread::Builder::new()
            .name("buffdeck-scan".into())
            .spawn(move || worker_loop(p, r, s))
            .ok();
        Self {
            pending,
            result,
            last_gen: AtomicU64::new(0),
            stop,
            handle: Mutex::new(handle),
        }
    }

    /// Queue a request. Requests sent before the worker picks them up are merged:
    /// a full scan stays a full scan, and live queries keep the latest one per slot.
    pub fn request(&self, req: ScanRequest) {
        let (lock, cv) = &*self.pending;
        if let Ok(mut g) = lock.lock() {
            match g.req.as_mut() {
                Some(cur) => {
                    cur.profiles = req.profiles;
                    cur.full |= req.full;
                    cur.hidden = req.hidden;
                    for q in req.live {
                        if let Some(existing) = cur.live.iter_mut().find(|x| x.slot == q.slot) {
                            *existing = q;
                        } else {
                            cur.live.push(q);
                        }
                    }
                }
                None => g.req = Some(req),
            }
            cv.notify_one();
        }
    }

    /// True while the worker thread is running. False when the thread could not
    /// start or has stopped; the caller can then fall back to a synchronous scan.
    pub fn is_alive(&self) -> bool {
        self.handle
            .lock()
            .map(|h| h.as_ref().is_some_and(|j| !j.is_finished()))
            .unwrap_or(false)
    }

    /// Return a new result if the worker finished one since the last call.
    pub fn poll(&self) -> Option<Arc<ScanOutput>> {
        let g = self.result.lock().ok()?;
        let out = g.as_ref()?;
        if out.generation > self.last_gen.load(Ordering::SeqCst) {
            let out = out.clone();
            drop(g);
            self.last_gen.store(out.generation, Ordering::SeqCst);
            Some(out)
        } else {
            None
        }
    }
}

impl Drop for ScanEngine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let (lock, cv) = &*self.pending;
        if let Ok(mut g) = lock.lock() {
            g.req = None;
        }
        cv.notify_all();
        if let Ok(mut h) = self.handle.lock()
            && let Some(h) = h.take()
        {
            let _ = h.join();
        }
    }
}

fn worker_loop(
    pending: Arc<(Mutex<Pending>, Condvar)>,
    result: Arc<Mutex<Option<Arc<ScanOutput>>>>,
    stop: Arc<AtomicBool>,
) {
    let mut chat_cache = ChatCache::new();
    let mut desktop_cache = DesktopCache::default();
    // Full merged list before incognito chats are filtered out.
    let mut base_chats: Arc<Vec<ChatSummary>> = Arc::new(Vec::new());
    let mut chats: Arc<Vec<ChatSummary>> = Arc::new(Vec::new());
    let mut desktop: Arc<DesktopData> = Arc::new(DesktopData::default());
    let mut kept_desktop = DesktopData::default();
    let mut stats_out: Arc<StatsSummary> = Arc::new(StatsSummary::default());
    let mut hidden_sig: Vec<HiddenChat> = Vec::new();
    let mut chats_rev: u64 = 0;
    let mut cli_rev: u64 = 0;
    let mut desktop_rev: u64 = 0;
    let mut generation: u64 = 0;
    let mut live_state: [(u64, i64, Option<ChatSummary>); MAX_CHAT_TABS] =
        std::array::from_fn(|_| (0, 0, None));
    let (lock, cv) = &*pending;
    loop {
        let req = {
            let mut g = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            loop {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(req) = g.req.take() {
                    break req;
                }
                g = match cv.wait(g) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
        };
        let mut base_changed = false;
        if req.full {
            let fresh = desktop::scan_cached(&mut desktop_cache).keep_failed_from(&kept_desktop);
            let desktop_changed = fresh != kept_desktop;
            if desktop_changed {
                kept_desktop = fresh.clone();
                desktop = Arc::new(fresh);
                desktop_rev += 1;
            }
            let new_chats = chat_cache.scan_arc(&req.profiles);
            let cli_changed = chat_cache.revision != cli_rev;
            if cli_changed {
                cli_rev = chat_cache.revision;
            }
            if cli_changed || desktop_changed {
                // Desktop threads live in the desktop app's SQLite files, not in
                // the CLI chat folders, so merge them here. History, STATS and
                // Visual read the merged list. With no desktop threads the CLI
                // snapshot already has this order, so share the Arc instead of
                // cloning every chat.
                base_chats = if desktop.threads.is_empty() {
                    new_chats.clone()
                } else {
                    Arc::new(desktop::merge_chats(new_chats.as_ref().clone(), &desktop))
                };
                base_changed = true;
            }
        }
        let hidden_changed = req.hidden != hidden_sig;
        if base_changed || hidden_changed {
            hidden_sig = req.hidden.clone();
            chats = if hidden_sig.is_empty() {
                base_chats.clone()
            } else {
                let visible = history::filter_hidden_chats(&base_chats, &hidden_sig);
                if visible.len() == base_chats.len() {
                    base_chats.clone()
                } else {
                    Arc::new(visible)
                }
            };
            stats_out = Arc::new(stats::compute_stats(&chats, 14));
            chats_rev += 1;
        }
        for q in &req.live {
            if q.slot >= MAX_CHAT_TABS {
                continue;
            }
            // Never hand a live chat summary of an incognito tab to the UI.
            if hidden_sig.iter().any(|h| h.tab == q.slot) {
                live_state[q.slot] = (q.ticket, q.started_at, None);
                continue;
            }
            let account = tab_account(q.slot);
            let chat = match req.profiles.iter().find(|p| p.slot == account) {
                Some(profile) => chat_cache.live_chat(profile, q.pid, q.since_ms),
                None => None,
            };
            live_state[q.slot] = (q.ticket, q.started_at, chat);
        }
        generation += 1;
        let live_chats: [Option<ChatSummary>; MAX_CHAT_TABS] =
            std::array::from_fn(|i| live_state[i].2.clone());
        let live_done: [(u64, i64); MAX_CHAT_TABS] =
            std::array::from_fn(|i| (live_state[i].0, live_state[i].1));
        let out = Arc::new(ScanOutput {
            generation,
            chats: chats.clone(),
            desktop: desktop.clone(),
            stats: stats_out.clone(),
            live_chats,
            live_done,
            chats_rev,
            desktop_rev,
        });
        if let Ok(mut g) = result.lock() {
            *g = Some(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Profile;

    fn profile_at(cfg: PathBuf) -> Profile {
        Profile {
            slot: 0,
            name: "Test".into(),
            email: None,
            logged_in: true,
            held: false,
            config_dir: cfg,
        }
    }

    /// Restores process env vars when dropped. Hold `TEST_ENV_LOCK` around it.
    struct EnvRestore(Vec<(&'static str, Option<std::ffi::OsString>)>);

    impl EnvRestore {
        fn apply(pairs: &[(&'static str, PathBuf)]) -> Self {
            let mut saved = Vec::with_capacity(pairs.len());
            for (key, value) in pairs {
                saved.push((*key, std::env::var_os(key)));
                unsafe { std::env::set_var(key, value) };
            }
            Self(saved)
        }
    }

    impl Drop for EnvRestore {
        fn drop(&mut self) {
            for (key, old) in self.0.drain(..) {
                match old {
                    Some(v) => unsafe { std::env::set_var(key, v) },
                    None => unsafe { std::env::remove_var(key) },
                }
            }
        }
    }

    /// Point the scan engine's home and desktop-home at temp folders so it
    /// never reads the user's real Freebuff config or desktop database.
    fn isolate_scan_env(base: &Path) -> EnvRestore {
        let home = base.join("buffdeck_home");
        let desktop = base.join("desktop_home");
        let _ = fs::create_dir_all(&home);
        let _ = fs::create_dir_all(&desktop);
        EnvRestore::apply(&[("BUFFDECK_HOME", home), ("BUFFDECK_DESKTOP_HOME", desktop)])
    }

    fn write_chat(cfg: &Path, name: &str, prompt: &str) -> PathBuf {
        let dir = cfg.join("projects").join("Work").join("chats").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("chat-messages.json"),
            format!(
                r#"[{{"variant":"user","id":"user-1000","content":"{prompt}"}},{{"variant":"ai","id":"ai-999-x","isComplete":true,"credits":0.5,"completionTime":"1s","blocks":[{{"type":"text","textType":"reasoning","content":"think"}},{{"type":"tool","toolName":"read_files","agentId":"main-agent"}},{{"type":"text","textType":"text","content":"answer to {prompt}"}}]}}]"#
            ),
        )
        .unwrap();
        fs::write(
            dir.join("log.jsonl"),
            format!(
                "{{\"level\":\"INFO\",\"pid\":123,\"msg\":\"Start agent main (run-1 - freebuff)\",\"timestamp\":\"2026-12-17T06:00:00.000Z\",\"data\":{{\"iteration\":1,\"contextTokenCount\":5000,\"prompt\":\"{prompt}\"}}}}\n{{\"level\":\"INFO\",\"pid\":123,\"msg\":\"End agent main (run-1 - freebuff)\",\"timestamp\":\"2026-12-17T06:00:01.000Z\",\"data\":{{\"iteration\":1,\"agentId\":\"main-agent\",\"duration\":1000,\"stepCreditsUsed\":0.25,\"toolCalls\":[{{\"toolName\":\"read_files\"}}]}}}}\n"
            ),
        )
        .unwrap();
        fs::write(dir.join("chat-title.txt"), format!("Title {prompt}\n")).unwrap();
        fs::write(dir.join("chat-meta.json"), "{}").unwrap();
        dir
    }

    #[test]
    fn cache_skips_unchanged_and_reparses_changed() {
        let base = std::env::temp_dir().join(format!("bd_scan_cache_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let cfg = base.join("freebuff");
        write_chat(&cfg, "2026-12-17T06-01-00.000Z", "one");
        write_chat(&cfg, "2026-12-17T06-02-00.000Z", "two");
        let d3 = write_chat(&cfg, "2026-12-17T06-03-00.000Z", "three");
        let profiles = vec![profile_at(cfg.clone())];
        let mut cache = ChatCache::new();
        let a = cache.scan_arc(&profiles);
        assert_eq!(a.len(), 3);
        assert_eq!(cache.parses, 3);
        assert!(
            a.iter().all(|c| c.transcript.is_empty()),
            "the full-list snapshot keeps no chat transcripts"
        );
        assert_eq!(a[0].last_prompt, "three");
        assert_eq!(a[0].project_root, "Work");
        assert_eq!(
            a[0].turn_answers,
            vec![("three".to_string(), "answer to three".to_string())]
        );
        assert_eq!(a[0].tool_calls, 1);
        assert_eq!(a[0].credits, 0.75);
        let b = cache.scan_arc(&profiles);
        assert_eq!(cache.parses, 3, "unchanged chats must not be parsed again");
        assert!(Arc::ptr_eq(&a, &b), "unchanged scan reuses the snapshot");
        assert_eq!(cache.revision, 1);
        // Change one chat: only that chat is parsed again.
        fs::write(d3.join("chat-title.txt"), "Renamed\n").unwrap();
        let c = cache.scan_arc(&profiles);
        assert_eq!(cache.parses, 4);
        assert_eq!(c[0].title, "Renamed");
        assert_eq!(cache.revision, 2);
        // Delete one chat and add another.
        fs::remove_dir_all(&d3).unwrap();
        write_chat(&cfg, "2026-12-17T06-04-00.000Z", "four");
        let d = cache.scan_arc(&profiles);
        assert_eq!(d.len(), 3);
        assert_eq!(cache.parses, 5);
        assert!(d.iter().any(|c| c.last_prompt == "four"));
        assert!(!d.iter().any(|c| c.chat_id == "2026-12-17T06-03-00.000Z"));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn live_chat_reuses_cache_and_picks_changed() {
        let base = std::env::temp_dir().join(format!("bd_scan_live_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let cfg = base.join("freebuff");
        let d1 = write_chat(&cfg, "2026-12-17T06-01-00.000Z", "old");
        let d2 = write_chat(&cfg, "2026-12-17T06-02-00.000Z", "newer");
        let log = fs::read_to_string(d1.join("log.jsonl"))
            .unwrap()
            .replace("\"pid\":123", "\"pid\":999");
        fs::write(d1.join("log.jsonl"), log).unwrap();
        let profiles = vec![profile_at(cfg.clone())];
        let mut cache = ChatCache::new();
        let a = cache.scan_arc(&profiles);
        assert_eq!(a.len(), 2);
        let parses = cache.parses;
        let c = cache
            .live_chat(&profiles[0], Some(123), 0)
            .expect("live chat");
        assert_eq!(c.last_prompt, "newer");
        assert!(
            !c.transcript.is_empty(),
            "the live summary carries the CHAT transcript"
        );
        assert_eq!(
            cache.parses,
            parses + 1,
            "first live lookup adds the transcript once"
        );
        let parses_live = cache.parses;
        let c = cache
            .live_chat(&profiles[0], Some(123), 0)
            .expect("live chat again");
        assert_eq!(c.last_prompt, "newer");
        assert_eq!(cache.parses, parses_live, "live summary is reused");
        let c = cache
            .live_chat(&profiles[0], Some(999), 0)
            .expect("old chat");
        assert_eq!(c.last_prompt, "old");
        assert_eq!(cache.parses, parses_live + 1);
        assert!(cache.live_chat(&profiles[0], Some(4242), 0).is_none());
        assert!(cache.live_chat(&profiles[0], Some(123), i64::MAX).is_none());
        // A change to the newest chat is picked up by the next live lookup.
        let msgs = fs::read_to_string(d2.join("chat-messages.json")).unwrap();
        let more = msgs.trim_end().trim_end_matches(']').to_string()
            + r#",{"variant":"user","id":"user-2000","content":"newest"},{"variant":"ai","id":"ai-1999-x","isComplete":true,"blocks":[{"type":"text","textType":"text","content":"latest answer"}]}]"#;
        fs::write(d2.join("chat-messages.json"), more).unwrap();
        let c = cache
            .live_chat(&profiles[0], Some(123), 0)
            .expect("updated chat");
        assert_eq!(c.last_prompt, "newest");
        assert_eq!(c.last_ai, "latest answer");
        assert!(c.last_ai_done);
        assert_eq!(cache.parses, parses_live + 2);
        // The next full scan rebuilds the snapshot from the updated cache.
        let b = cache.scan_arc(&profiles);
        assert_eq!(b[0].last_prompt, "newest");
        assert!(
            b[0].transcript.is_empty(),
            "the rebuilt snapshot drops the transcript again"
        );
        assert_eq!(cache.revision, 2);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn large_run_state_and_odd_shapes_parse() {
        let base = std::env::temp_dir().join(format!("bd_scan_rs_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let dir = base
            .join("projects")
            .join("Work")
            .join("chats")
            .join("2026-12-17T06-01-00.000Z");
        fs::create_dir_all(&dir).unwrap();
        let pad = "x".repeat(200_000);
        let rs = format!(
            r#"{{"sessionState":{{"fileContext":{{"cwd":"/home/me/proj","projectRoot":"/home/me/proj"}},"big":"{pad}","nested":{{"a":[1,2,3],"b":"{pad}"}}}},"other":{{"k":"v"}}}}"#
        );
        fs::write(dir.join("run-state.json"), rs).unwrap();
        fs::write(dir.join("chat-title.txt"), "T\n").unwrap();
        let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
        assert_eq!(chat.project_root, "/home/me/proj");
        // A wrong-typed cwd falls back to projectRoot, like the value reader did.
        fs::write(
            dir.join("run-state.json"),
            r#"{"sessionState":{"fileContext":{"cwd":5,"projectRoot":"/fallback/root"}}}"#,
        )
        .unwrap();
        let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
        assert_eq!(chat.project_root, "/fallback/root");
        // Odd block shapes still parse through the value fallback.
        fs::write(
            dir.join("chat-messages.json"),
            r#"[{"variant":"user","content":"q"},{"variant":"ai","isComplete":true,"content":"fallback answer","blocks":"not-an-array"}]"#,
        )
        .unwrap();
        let chat = history::parse_chat_dir(0, "Work", &dir).expect("chat");
        assert_eq!(chat.last_ai, "fallback answer");
        assert!(chat.last_ai_done);
        assert_eq!(
            chat.turn_answers,
            vec![("q".to_string(), "fallback answer".to_string())]
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn engine_answers_live_requests() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("bd_scan_eng_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let _env = isolate_scan_env(&base);
        let cfg = base.join("freebuff");
        write_chat(&cfg, "2026-12-17T06-01-00.000Z", "hello");
        let profiles = vec![profile_at(cfg.clone())];
        let engine = ScanEngine::start();
        engine.request(ScanRequest {
            profiles: profiles.clone(),
            full: false,
            live: vec![LiveQuery {
                slot: 0,
                pid: Some(123),
                since_ms: 0,
                started_at: 77,
                ticket: 9,
            }],
            hidden: Vec::new(),
        });
        let mut got = None;
        for _ in 0..400 {
            if let Some(out) = engine.poll() {
                got = Some(out);
                break;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        let out = got.expect("engine result");
        assert_eq!(out.live_done[0], (9, 77));
        assert_eq!(
            out.live_chats[0].as_ref().map(|c| c.last_prompt.as_str()),
            Some("hello")
        );
        assert_eq!(out.live_done[1].0, 0);
        drop(engine);
        let _ = fs::remove_dir_all(&base);
    }

    fn wait_out(engine: &ScanEngine) -> Arc<ScanOutput> {
        for _ in 0..600 {
            if let Some(out) = engine.poll() {
                return out;
            }
            thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("engine result");
    }

    #[test]
    fn engine_hides_incognito_chat_and_restores_it_when_cleared() {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("bd_scan_hidden_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let _env = isolate_scan_env(&base);
        let cfg = base.join("freebuff");
        // write_chat logs pid 123 for the first chat; give the second pid 999.
        write_chat(&cfg, "2026-12-17T06-01-00.000Z", "secret");
        let d2 = write_chat(&cfg, "2026-12-17T06-02-00.000Z", "visible");
        let log = fs::read_to_string(d2.join("log.jsonl"))
            .unwrap()
            .replace("\"pid\":123", "\"pid\":999");
        fs::write(d2.join("log.jsonl"), log).unwrap();
        let profiles = vec![profile_at(cfg.clone())];
        let engine = ScanEngine::start();
        let hidden = vec![HiddenChat {
            tab: 0,
            slot: 0,
            pid: Some(123),
            since_ms: 0,
        }];
        engine.request(ScanRequest {
            profiles: profiles.clone(),
            full: true,
            live: vec![LiveQuery {
                slot: 0,
                pid: Some(123),
                since_ms: 0,
                started_at: 55,
                ticket: 3,
            }],
            hidden: hidden.clone(),
        });
        let out = wait_out(&engine);
        assert_eq!(out.chats.len(), 1);
        assert_eq!(out.chats[0].last_prompt, "visible");
        assert_eq!(out.stats.chats, 1, "stats must exclude the incognito chat");
        // The live lookup for the incognito tab must not return its chat.
        assert!(out.live_chats[0].is_none());
        assert_eq!(out.live_done[0], (3, 55));
        let rev = out.chats_rev;
        // Hidden cleared (tab closed): the chat is listed again and stats refresh.
        engine.request(ScanRequest {
            profiles: profiles.clone(),
            full: false,
            live: Vec::new(),
            hidden: Vec::new(),
        });
        let out = wait_out(&engine);
        assert_eq!(out.chats.len(), 2);
        assert_eq!(
            out.stats.chats, 2,
            "stats rebuild when the incognito chat returns"
        );
        assert_eq!(out.chats_rev, rev + 1);
        drop(engine);
        let _ = fs::remove_dir_all(&base);
    }
}
