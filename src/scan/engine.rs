use super::chat::ChatCache;
use crate::config::{MAX_CHAT_TABS, Profile, tab_account};
use crate::desktop::{self, DesktopCache, DesktopData};
use crate::history::{self, ChatSummary, HiddenChat};
use crate::stats::{self, StatsSummary};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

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
    wake: Arc<Mutex<Option<crate::app::wake::AppWake>>>,
}

impl ScanEngine {
    pub fn start() -> Self {
        let pending = Arc::new((Mutex::new(Pending { req: None }), Condvar::new()));
        let result: Arc<Mutex<Option<Arc<ScanOutput>>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let p = pending.clone();
        let r = result.clone();
        let s = stop.clone();
        let wake: Arc<Mutex<Option<crate::app::wake::AppWake>>> = Arc::new(Mutex::new(None));
        let w = wake.clone();
        let handle = thread::Builder::new()
            .name("buffdeck-scan".into())
            .spawn(move || worker_loop(p, r, s, w))
            .ok();
        Self {
            pending,
            result,
            last_gen: AtomicU64::new(0),
            stop,
            handle: Mutex::new(handle),
            wake,
        }
    }

    /// Wake handle for the UI tick when a scan result is ready.
    pub fn set_waker(&self, wake: crate::app::wake::AppWake) {
        if let Ok(mut g) = self.wake.lock() {
            *g = Some(wake);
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
    wake: Arc<Mutex<Option<crate::app::wake::AppWake>>>,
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
        let w = wake.lock().ok().and_then(|g| g.clone());
        if let Some(w) = w {
            w.notify_full();
        }
    }
}
