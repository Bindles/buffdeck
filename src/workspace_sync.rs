//! Multi-PC sharing of the workspace index.
//!
//! Every ~30 s (in a background thread, never on the UI thread) this PC asks
//! each paired PC with agent trust for its signed `POST /workspace-index` and
//! caches the newest copy under BuffDeck's own home (`workspace_peers.json`,
//! mode 0600). `cached_peers()` and `merged_index()` are cheap local reads for
//! the UI. Network errors are silent; the last good copy stays cached.

use crate::control::Control;
use crate::project_index::{self, INDEX_VERSION, WorkspaceIndex};
use serde_json::Value;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::thread;

/// Most peer indexes kept in the cache.
pub const MAX_PEERS: usize = 16;
/// Minimum time between background sync rounds.
pub const SYNC_INTERVAL_MS: i64 = 30_000;
/// Per-peer network timeout for the index request. A peer with many projects
/// builds its index on demand (about 13 s for 86 projects on Windows), and
/// the request runs on a background thread, so allow time for a full build.
const SYNC_TIMEOUT_MS: u64 = 20_000;

static INFLIGHT: AtomicBool = AtomicBool::new(false);
static LAST_MS: AtomicI64 = AtomicI64::new(0);
static CHANGED: AtomicBool = AtomicBool::new(false);

/// One paired PC to ask for its index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyncTarget {
    pub(crate) name: String,
    pub(crate) addr: String,
}

/// Cache file under BuffDeck's own home (`workspace_peers.json`).
pub fn cache_path() -> PathBuf {
    crate::config::buffdeck_home().join("workspace_peers.json")
}

/// Normalize one peer index: must match the index version, carry a PC name,
/// and all its rows are marked remote and capped.
fn sanitize_peer(mut index: WorkspaceIndex) -> Option<WorkspaceIndex> {
    if index.version != INDEX_VERSION {
        return None;
    }
    let pc = index.pc.trim().to_string();
    if pc.is_empty() {
        return None;
    }
    index.pc = pc.clone();
    for p in &mut index.projects {
        p.pc = pc.clone();
        p.remote = true;
        p.changed.truncate(project_index::MAX_CHANGED);
    }
    for r in &mut index.timeline {
        r.pc = pc.clone();
        r.remote = true;
        r.changed.truncate(project_index::MAX_CHANGED);
    }
    index.projects.truncate(project_index::MAX_PROJECTS);
    index.timeline.truncate(project_index::MAX_TIMELINE);
    Some(index)
}

/// Insert or replace one peer by PC name (ASCII-case-insensitive), skip this
/// PC, and keep at most [`MAX_PEERS`] peers (newest `generated_ms` win).
fn upsert_peer(list: &mut Vec<WorkspaceIndex>, local_pc: &str, raw: WorkspaceIndex) -> bool {
    let Some(index) = sanitize_peer(raw) else {
        return false;
    };
    let local = local_pc.trim();
    if !local.is_empty() && index.pc.eq_ignore_ascii_case(local) {
        return false;
    }
    if let Some(slot) = list
        .iter_mut()
        .find(|p| p.pc.eq_ignore_ascii_case(&index.pc))
    {
        *slot = index;
    } else {
        list.push(index);
    }
    if list.len() > MAX_PEERS {
        list.sort_by_key(|p| std::cmp::Reverse(p.generated_ms));
        list.truncate(MAX_PEERS);
    }
    true
}

/// Parse the cache text into clean peer indexes (bad rows are skipped).
fn parse_cache_text(text: &str, local_pc: &str) -> Vec<WorkspaceIndex> {
    let Ok(raw) = serde_json::from_str::<Vec<WorkspaceIndex>>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in raw {
        upsert_peer(&mut out, local_pc, item);
    }
    out
}

fn cache_text(peers: &[WorkspaceIndex]) -> String {
    serde_json::to_string(peers).unwrap_or_else(|_| "[]".to_string())
}

/// Read cached peer indexes from a specific cache file.
fn load_cache_from(path: &Path, local_pc: &str) -> Vec<WorkspaceIndex> {
    match fs::read_to_string(path) {
        Ok(text) => parse_cache_text(&text, local_pc),
        Err(_) => Vec::new(),
    }
}

/// Write the peer cache atomically (temp file + rename, mode 0600).
fn write_cache_to(path: &Path, peers: &[WorkspaceIndex]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let bytes = cache_text(peers);
    {
        let mut f = crate::platform::create_private(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes.as_bytes()).map_err(|e| e.to_string())?;
        f.flush().map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    crate::platform::set_private(path);
    Ok(())
}

/// Cached indexes from paired PCs, newest copy per PC.
pub fn cached_peers() -> Vec<WorkspaceIndex> {
    load_cache_from(&cache_path(), &project_index::local_pc_name())
}

/// Parse one `POST /workspace-index` reply. Returns `None` for an error reply,
/// a bad index, a wrong version, or an index that names this PC.
pub(crate) fn parse_index_response(resp: &str, local_pc: &str) -> Option<WorkspaceIndex> {
    let v: Value = serde_json::from_str(resp).ok()?;
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        return None;
    }
    let raw: WorkspaceIndex = serde_json::from_value(v.get("index").cloned()?).ok()?;
    let index = sanitize_peer(raw)?;
    let local = local_pc.trim();
    if !local.is_empty() && index.pc.eq_ignore_ascii_case(local) {
        return None;
    }
    Some(index)
}

/// Paired PCs this PC may ask for an index: a current route with an address,
/// paired in `peers.json` with agent (chat) trust or higher, not this PC.
pub(crate) fn peer_targets(control: &Arc<Control>) -> (String, Vec<SyncTarget>) {
    let local = control.local_pc_name();
    let routes = {
        let Ok(g) = control.inner.lock() else {
            return (local, Vec::new());
        };
        g.routes.peers.clone()
    };
    let list = crate::peers::load_peers();
    let mut out: Vec<SyncTarget> = Vec::new();
    for p in &routes {
        let name = p.name.trim();
        let addr = p.addr.trim();
        if name.is_empty() || addr.is_empty() || name.eq_ignore_ascii_case(&local) {
            continue;
        }
        let Some(paired) = crate::peers::find_peer(&list, name) else {
            continue;
        };
        if !paired.trust.allows_chat() {
            continue;
        }
        if out.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        out.push(SyncTarget {
            name: name.to_string(),
            addr: addr.to_string(),
        });
    }
    (local, out)
}

/// Ask one peer for its workspace index with a signed request.
fn fetch_peer_index(
    target: &SyncTarget,
    local_name: &str,
    timeout_ms: u64,
) -> Result<WorkspaceIndex, String> {
    let url = format!("http://{}/workspace-index", target.addr.trim());
    let resp = crate::control::signed_post_json(&url, "{}", timeout_ms, &target.name, local_name)?;
    parse_index_response(&resp, local_name)
        .ok_or_else(|| "peer sent an invalid workspace index".to_string())
}

/// One blocking sync round over the given peers. Keeps offline peers' last
/// good entry, writes the cache only when something changed, and returns true
/// when the cache was updated.
fn sync_round(targets: &[SyncTarget], local_name: &str, path: &Path, timeout_ms: u64) -> bool {
    let before = fs::read_to_string(path).unwrap_or_default();
    let mut peers = parse_cache_text(&before, local_name);
    let before_norm = cache_text(&peers);
    let mut any = false;
    for target in targets {
        match fetch_peer_index(target, local_name, timeout_ms) {
            Ok(index) => {
                if upsert_peer(&mut peers, local_name, index) {
                    any = true;
                }
            }
            Err(_) => {
                // Offline or refused: keep the last cached copy, stay silent.
            }
        }
    }
    if !any {
        return false;
    }
    let after = cache_text(&peers);
    if after == before_norm {
        return false;
    }
    write_cache_to(path, &peers).is_ok()
}

/// Periodic sync hook called from the app tick. Never blocks the UI thread;
/// returns true when the cached peer set changed since the last call.
pub fn sync_tick(control: &Arc<Control>, now_ms: i64) -> bool {
    let changed = CHANGED.swap(false, Ordering::Relaxed);
    if now_ms.saturating_sub(LAST_MS.load(Ordering::Relaxed)) < SYNC_INTERVAL_MS {
        return changed;
    }
    if INFLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
        .is_err()
    {
        return changed;
    }
    LAST_MS.store(now_ms, Ordering::Relaxed);
    let (local_name, targets) = peer_targets(control);
    if targets.is_empty() {
        INFLIGHT.store(false, Ordering::Release);
        return changed;
    }
    thread::spawn(move || {
        let updated = sync_round(&targets, &local_name, &cache_path(), SYNC_TIMEOUT_MS);
        INFLIGHT.store(false, Ordering::Release);
        if updated {
            CHANGED.store(true, Ordering::Relaxed);
        }
    });
    changed
}

/// Local index plus all cached remote peers, merged.
pub fn merged_index(now_ms: i64) -> WorkspaceIndex {
    let mut idx = project_index::build_local_index(now_ms);
    let local = idx.pc.clone();
    for peer in cached_peers() {
        if !local.trim().is_empty() && peer.pc.eq_ignore_ascii_case(local.trim()) {
            continue;
        }
        project_index::merge_remote(&mut idx, &peer);
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicU32, Ordering as AtomicOrdering};

    static SEQ: AtomicU32 = AtomicU32::new(0);

    fn temp_file(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, AtomicOrdering::Relaxed);
        std::env::temp_dir().join(format!(
            "buffdeck-workspace-sync-{}-{}-{tag}-{n}.json",
            std::process::id(),
            crate::util::now_ms()
        ))
    }

    fn sample_index(pc: &str, title: &str, generated_ms: i64) -> WorkspaceIndex {
        WorkspaceIndex {
            version: INDEX_VERSION,
            pc: pc.to_string(),
            generated_ms,
            projects: vec![project_index::ProjectEntry {
                name: title.to_string(),
                path: format!("/work/{}", title.to_lowercase()),
                pc: pc.to_string(),
                branch: "main".into(),
                last_ms: generated_ms,
                ..Default::default()
            }],
            timeline: vec![project_index::ActivityRow {
                id: format!("{pc}-{title}"),
                engine: project_index::ENGINE_FREEBUFF_CLI.into(),
                kind: "chat".into(),
                project: title.to_string(),
                pc: pc.to_string(),
                title: title.to_string(),
                updated_ms: generated_ms,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn cache_text_skips_own_pc_bad_rows_and_replaces_duplicates() {
        let old = sample_index("pc-b", "old", 10);
        let newer = sample_index("pc-b", "new", 20);
        let a = sample_index("pc-a", "alpha", 15);
        let wrong_version = WorkspaceIndex {
            version: INDEX_VERSION + 9,
            ..sample_index("pc-c", "skip", 30)
        };
        let empty_pc = sample_index("  ", "skip", 31);
        let own = sample_index("pc-local", "skip", 32);
        let raw =
            serde_json::to_string(&vec![old, a, newer, wrong_version, empty_pc, own]).unwrap();
        let peers = parse_cache_text(&raw, "PC-LOCAL");
        assert_eq!(peers.len(), 2);
        let b = peers.iter().find(|p| p.pc == "pc-b").unwrap();
        assert_eq!(b.timeline[0].title, "new");
        assert_eq!(b.generated_ms, 20);
        assert!(b.projects.iter().all(|p| p.remote));
        assert!(b.timeline.iter().all(|r| r.remote));
        assert!(peers.iter().all(|p| p.pc != "pc-local"));
        assert!(parse_cache_text("not json", "pc-local").is_empty());
        assert!(parse_cache_text("{}", "pc-local").is_empty());
    }

    #[test]
    fn upsert_peer_caps_the_cache_at_max_peers_and_skips_local() {
        let mut list = Vec::new();
        for i in 0..(MAX_PEERS + 4) {
            let idx = sample_index(&format!("pc-{i:02}"), &format!("t{i}"), i as i64);
            assert!(upsert_peer(&mut list, "pc-local", idx));
        }
        assert_eq!(list.len(), MAX_PEERS);
        // The newest generated_ms values survive.
        assert!(list.iter().all(|p| p.generated_ms >= 4));
        // Replacing an existing PC does not grow the list.
        let mut list2 = list.clone();
        let dup = sample_index("pc-19", "replaced", 999);
        assert!(upsert_peer(&mut list2, "pc-local", dup));
        assert_eq!(list2.len(), MAX_PEERS);
        let slot = list2.iter().find(|p| p.pc == "pc-19").unwrap();
        assert_eq!(slot.generated_ms, 999);
        // Own PC is refused.
        let own = sample_index("pc-local", "own", 1000);
        assert!(!upsert_peer(&mut list2, "pc-local", own));
    }

    #[test]
    fn cache_file_roundtrip_and_malformed_tolerance() {
        let path = temp_file("roundtrip");
        let peers = vec![
            sample_index("pc-b", "beta", 20),
            sample_index("pc-a", "alpha", 10),
        ];
        write_cache_to(&path, &peers).unwrap();
        let loaded = load_cache_from(&path, "pc-local");
        let mut expected = peers.clone();
        for p in &mut expected {
            for row in &mut p.projects {
                row.pc = p.pc.clone();
                row.remote = true;
            }
            for row in &mut p.timeline {
                row.pc = p.pc.clone();
                row.remote = true;
            }
        }
        assert_eq!(loaded, expected);
        // Writing again is fine (atomic replace).
        let mut peers2 = peers.clone();
        peers2[0].generated_ms = 30;
        write_cache_to(&path, &peers2).unwrap();
        assert_eq!(load_cache_from(&path, "pc-local")[0].generated_ms, 30);
        // Malformed cache is tolerated and read as empty.
        fs::write(&path, "{broken").unwrap();
        assert!(load_cache_from(&path, "pc-local").is_empty());
        // Missing cache is empty.
        let _ = fs::remove_file(&path);
        assert!(load_cache_from(&path, "pc-local").is_empty());
    }

    #[test]
    fn parse_index_response_accepts_only_good_peer_indexes() {
        let idx = sample_index("pc-b", "beta", 42);
        let good = json!({"ok": true, "index": idx}).to_string();
        let parsed = parse_index_response(&good, "pc-local").unwrap();
        assert_eq!(parsed.pc, "pc-b");
        assert!(parsed.projects[0].remote);
        assert!(parsed.timeline[0].remote);

        let refused = parse_index_response(r#"{"ok":false,"error":"no"}"#, "pc-local");
        assert!(refused.is_none());
        let missing = parse_index_response(r#"{"ok":true}"#, "pc-local");
        assert!(missing.is_none());
        let wrong_version = json!({
            "ok": true,
            "index": {"version": INDEX_VERSION + 1, "pc": "pc-b"}
        })
        .to_string();
        assert!(parse_index_response(&wrong_version, "pc-local").is_none());
        let own_pc = json!({"ok": true, "index": sample_index("pc-local", "own", 1)}).to_string();
        assert!(parse_index_response(&own_pc, "pc-local").is_none());
        let empty_pc = json!({"ok": true, "index": sample_index("", "x", 1)}).to_string();
        assert!(parse_index_response(&empty_pc, "pc-local").is_none());
        assert!(parse_index_response("garbage", "pc-local").is_none());
    }

    #[test]
    fn failed_peer_sync_is_silent_and_keeps_cache() {
        let path = temp_file("offline");
        let old = vec![sample_index("pc-old", "saved", 5)];
        write_cache_to(&path, &old).unwrap();
        let before = load_cache_from(&path, "pc-local");
        assert_eq!(before.len(), 1);
        // Port 1 on loopback refuses at once; the round must not block or
        // touch the cache when no peer answers.
        let targets = vec![SyncTarget {
            name: "pc-dead".into(),
            addr: "127.0.0.1:1".into(),
        }];
        assert!(!sync_round(&targets, "pc-local", &path, 150));
        assert_eq!(load_cache_from(&path, "pc-local"), before);
        // No peers at all: nothing happens and no file is created.
        let empty_path = temp_file("none");
        assert!(!sync_round(&[], "pc-local", &empty_path, 150));
        assert!(!empty_path.exists());
    }
}
