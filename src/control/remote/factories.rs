//! Factory home PC and lease marker helpers (ONE-SPEC §5.7, §5.11, D14).
#![allow(dead_code)]

use super::super::*;
use crate::config::{self, Settings};
use crate::factory::PcUse;
use crate::folder;
use crate::usage::UsageRow;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A factory lease is renewed every tick and ends when the run ends.
pub const LEASE_TTL_MS: i64 = 30_000;
/// The receiver accepts only these factory actions on a directory root.
pub const FACTORY_ACTIONS: [&str; 4] = ["run", "stop", "lease", "open"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryLease {
    pub root: String,
    pub pc: String,
    #[serde(default)]
    pub expires_at: i64,
}

/// One accepted factory action for the app tick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactoryCommand {
    pub root: String,
    pub action: String,
    pub peer: String,
    pub at_ms: i64,
}

impl Control {
    /// Signed `POST /factory-action` from a paired PC. Accepts only run, stop,
    /// lease and open on a directory root; refuses trust below agent.
    pub fn handle_remote_factory_action(&self, peer: &str, body: &str) -> Value {
        #[derive(Deserialize)]
        struct In {
            #[serde(default)]
            root: String,
            #[serde(default)]
            action: String,
        }
        if body.len() > 4096 {
            return err_json("factory action request is too large");
        }
        let Ok(a) = serde_json::from_str::<In>(body) else {
            return err_json("bad factory action JSON");
        };
        let action = match valid_factory_action(&a.action) {
            Ok(a) => a,
            Err(e) => return err_json(&e),
        };
        let trust = self.peer_trust(peer);
        if !trust.allows_chat() {
            return json!({
                "ok": false, "forbidden": true,
                "error": format!(
                    "peer {} has trust {}: remote factory actions need trust agent",
                    peer.trim(),
                    trust.as_str()
                )
            });
        }
        let raw = a.root.trim();
        if raw.is_empty() || raw.len() > 1024 || raw.contains('\0') {
            return err_json("factory action needs a directory root");
        }
        let dir = match folder::directory_of(Path::new(raw)) {
            Ok(d) => d,
            Err(e) => return err_json(&e),
        };
        let root = dir.root.to_string_lossy().to_string();
        let key = folder::root_key(&root);
        let now = now_ms();
        let local = self.local_pc_name();
        match action {
            "lease" => {
                let lease = match write_lease(&dir.root, &local, now, LEASE_TTL_MS) {
                    Ok(l) => l,
                    Err(e) => return err_json(&e),
                };
                if let Ok(mut g) = self.inner.lock() {
                    g.factory_leases.insert(key, lease.clone());
                }
                json!({
                    "ok": true,
                    "action": "lease",
                    "root": lease.root,
                    "pc": lease.pc,
                    "expires_at": lease.expires_at
                })
            }
            "run" => {
                let in_memory = self
                    .inner
                    .lock()
                    .map(|g| {
                        g.factory_leases
                            .get(&key)
                            .map(|l| l.pc.eq_ignore_ascii_case(&local) && l.expires_at > now)
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !in_memory && !lease_is_live(&dir.root, &local, now) {
                    return err_json("lease required before run");
                }
                if let Ok(mut g) = self.inner.lock() {
                    g.factory_commands.push_back(FactoryCommand {
                        root: root.clone(),
                        action: "run".into(),
                        peer: peer.to_string(),
                        at_ms: now,
                    });
                }
                json!({"ok": true, "action": "run", "root": root, "queued": true})
            }
            "stop" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.factory_leases.remove(&key);
                    g.factory_commands.push_back(FactoryCommand {
                        root: root.clone(),
                        action: "stop".into(),
                        peer: peer.to_string(),
                        at_ms: now,
                    });
                }
                release_lease(&dir.root);
                json!({"ok": true, "action": "stop", "root": root})
            }
            "open" => {
                if let Ok(mut g) = self.inner.lock() {
                    g.factory_commands.push_back(FactoryCommand {
                        root: root.clone(),
                        action: "open".into(),
                        peer: peer.to_string(),
                        at_ms: now,
                    });
                }
                json!({"ok": true, "action": "open", "root": root, "queued": true})
            }
            _ => err_json("remote factory actions only: run, stop, lease, open"),
        }
    }

    /// Send one signed `/factory-action` call to a paired PC. An offline peer
    /// returns an error and never moves anything silently.
    pub fn send_factory_action(&self, peer: &str, root: &str, action: &str) -> Value {
        let action = match valid_factory_action(action) {
            Ok(a) => a,
            Err(e) => return err_json(&e),
        };
        let root = root.trim();
        if root.is_empty() || root.len() > 1024 || root.contains('\0') {
            return err_json("factory action needs a directory root");
        }
        let routes = match self.inner.lock() {
            Ok(g) => g.routes.clone(),
            Err(_) => return err_json("state error"),
        };
        let name = peer.trim();
        let Some(rp) = routes
            .peers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
        else {
            return err_json(&format!(
                "{} is offline (no fleet address yet); factory waits, no silent move",
                name
            ));
        };
        if !routes.sharing || routes.fleet_port == 0 || routes.local_ip.is_empty() {
            return err_json(
                "SHARE ON LAN is off on this PC. Turn it on so factory actions can reach other PCs.",
            );
        }
        let local = self.local_pc_name();
        let body = json!({"root": root, "action": action}).to_string();
        let url = format!("http://{}/factory-action", rp.addr);
        match signed_post_status(&url, &body, 3000, &rp.name, &local) {
            Ok((200, resp)) => serde_json::from_str::<Value>(&resp)
                .unwrap_or_else(|_| err_json("bad reply from the other PC")),
            Ok((status, resp)) => {
                let msg = serde_json::from_str::<Value>(&resp)
                    .ok()
                    .and_then(|v| {
                        v.get("error")
                            .and_then(|e| e.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| format!("{} returned HTTP {}", rp.name, status));
                err_json(&msg)
            }
            Err(e) => {
                if e.starts_with("connect:") || e.starts_with("resolve:") {
                    err_json(&format!(
                        "{} is offline ({}); factory waits, no silent move",
                        rp.name, e
                    ))
                } else {
                    err_json(&e)
                }
            }
        }
    }

    /// Actions queued by signed peer calls, drained by the app tick.
    pub fn take_factory_commands(&self) -> Vec<FactoryCommand> {
        self.inner
            .lock()
            .map(|mut g| g.factory_commands.drain(..).collect())
            .unwrap_or_default()
    }
}

pub fn lease_path(root: &Path) -> PathBuf {
    root.join(".buffdeck").join("factory-lease.json")
}

fn canon_root(root: &Path) -> PathBuf {
    folder::directory_of(root)
        .map(|d| d.root)
        .unwrap_or_else(|_| root.to_path_buf())
}

/// Write the lease marker under `<root>/.buffdeck/factory-lease.json`.
pub fn write_lease(
    root: &Path,
    pc: &str,
    now_ms: i64,
    ttl_ms: i64,
) -> Result<FactoryLease, String> {
    let dir = folder::directory_of(root)?;
    let pc = pc.trim();
    if pc.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let lease = FactoryLease {
        root: dir.root.to_string_lossy().to_string(),
        pc: pc.to_string(),
        expires_at: now_ms.saturating_add(ttl_ms.max(1)),
    };
    let path = lease_path(&dir.root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    let body = serde_json::to_string_pretty(&lease)
        .map_err(|e| format!("cannot encode factory lease: {}", e))?;
    std::fs::write(&path, body).map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
    Ok(lease)
}

/// Read the lease marker, or `None` when missing or corrupt.
pub fn read_lease(root: &Path) -> Option<FactoryLease> {
    let path = lease_path(&canon_root(root));
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<FactoryLease>(&text).ok()
}

/// True when the marker belongs to `pc` (case-insensitive) and has not expired.
pub fn lease_is_live(root: &Path, pc: &str, now_ms: i64) -> bool {
    let pc = pc.trim();
    if pc.is_empty() {
        return false;
    }
    read_lease(root)
        .map(|l| l.pc.eq_ignore_ascii_case(pc) && l.expires_at > now_ms)
        .unwrap_or(false)
}

/// Remove the lease marker; true when one existed and is gone.
pub fn release_lease(root: &Path) -> bool {
    let path = lease_path(&canon_root(root));
    path.is_file() && std::fs::remove_file(path).is_ok()
}

pub fn this_pc(settings: &Settings) -> String {
    let name = settings.machine_name.trim();
    if name.is_empty() {
        config::hostname()
    } else {
        name.to_string()
    }
}

/// Home PC for one factory: the `Settings.factory_home_pc` override wins, else
/// the most recent token use, else this PC.
pub fn home_pc_for_root(
    settings: &Settings,
    root: &str,
    this_pc: &str,
    uses: &[UsageRow],
    peer_uses: &[PcUse],
) -> String {
    let key = folder::root_key(root);
    let chosen = settings
        .factory_home_pc
        .iter()
        .find(|(k, _)| folder::root_key(k) == key)
        .map(|(_, v)| v.clone());
    crate::factory::home_pc_for(root, this_pc, uses, peer_uses, chosen.as_deref())
}

/// Store the home PC override for one canonical directory root.
pub fn set_home_pc(settings: &mut Settings, root: &str, pc: &str) -> Result<String, String> {
    let pc = pc.trim();
    if pc.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let canon = folder::directory_of(Path::new(root))
        .map(|d| d.root.to_string_lossy().to_string())
        .unwrap_or_else(|_| root.trim().to_string());
    if canon.is_empty() {
        return Err("No project folder is open.".to_string());
    }
    let key = folder::root_key(&canon);
    settings
        .factory_home_pc
        .retain(|k, _| folder::root_key(k) != key);
    settings
        .factory_home_pc
        .insert(canon.clone(), pc.to_string());
    Ok(canon)
}

/// Move a factory's home PC. A move to another PC also pins the factory when
/// it was not pinned; a 5th pin fails before the home PC changes.
pub fn move_home_pc(
    settings: &mut Settings,
    root: &str,
    target_pc: &str,
    this_pc: &str,
) -> Result<String, String> {
    let target = target_pc.trim();
    if target.is_empty() {
        return Err("PC name is empty".to_string());
    }
    let dir = folder::directory_of(Path::new(root))?;
    let canon = dir.root.to_string_lossy().to_string();
    if !target.eq_ignore_ascii_case(this_pc.trim())
        && !folder::is_pinned(&settings.factory_pins, &canon)
    {
        folder::toggle_pin(&mut settings.factory_pins, &canon)?;
    }
    set_home_pc(settings, &canon, target)?;
    Ok(canon)
}

/// Validate a factory action; remote settings, accounts, models and shell are refused.
pub fn valid_factory_action(action: &str) -> Result<&'static str, String> {
    let clean = action.trim().to_ascii_lowercase();
    for allowed in FACTORY_ACTIONS {
        if clean == allowed {
            return Ok(allowed);
        }
    }
    Err("remote factory actions only: run, stop, lease, open".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Settings;
    use crate::folder;
    use crate::usage::UsageRow;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "buffdeck-remote-factory-{}-{}-{}",
            std::process::id(),
            tag,
            SEQ.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn root_text(dir: &Path) -> String {
        folder::directory_of(dir)
            .unwrap()
            .root
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn lease_marker_is_written_live_and_released() {
        let base = temp_dir("lease");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let lease = write_lease(&app, "PC-A", 1_000, LEASE_TTL_MS).unwrap();
        assert_eq!(lease.pc, "PC-A");
        assert_eq!(lease.root, root_text(&app));
        assert_eq!(lease.expires_at, 1_000 + LEASE_TTL_MS);
        assert!(lease_path(&app).is_file());
        assert!(lease_is_live(&app, "pc-a", 1_500));
        assert!(lease_is_live(&app, "PC-A", 1_000 + LEASE_TTL_MS - 1));
        assert!(!lease_is_live(&app, "PC-A", 1_000 + LEASE_TTL_MS));
        assert!(!lease_is_live(&app, "PC-B", 1_500));
        assert!(release_lease(&app));
        assert!(read_lease(&app).is_none());
        assert!(!release_lease(&app));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn lease_on_missing_folder_is_empty() {
        let base = temp_dir("missing");
        let gone = base.join("gone");
        assert!(read_lease(&gone).is_none());
        assert!(!lease_is_live(&gone, "PC-A", 1));
        assert!(write_lease(&gone, "PC-A", 1, LEASE_TTL_MS).is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn set_home_pc_stores_canonical_root_and_replaces_same_root() {
        let base = temp_dir("home");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        let stored = set_home_pc(&mut settings, &app.to_string_lossy(), "PC-B").unwrap();
        assert_eq!(stored, root);
        assert_eq!(settings.factory_home_pc.len(), 1);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-B")
        );
        assert!(set_home_pc(&mut settings, &format!("{root}/"), "PC-C").is_ok());
        assert_eq!(settings.factory_home_pc.len(), 1);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-C")
        );
        assert!(set_home_pc(&mut settings, &root, "  ").is_err());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn move_home_pc_pins_on_move_and_honours_pin_cap() {
        let base = temp_dir("move");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        // Moving to this PC does not pin.
        move_home_pc(&mut settings, &root, "PC-A", "PC-A").unwrap();
        assert!(settings.factory_pins.is_empty());
        // Moving to another PC pins the factory.
        move_home_pc(&mut settings, &root, "PC-B", "PC-A").unwrap();
        assert_eq!(settings.factory_pins, vec![root.clone()]);
        assert_eq!(
            settings.factory_home_pc.get(&root).map(String::as_str),
            Some("PC-B")
        );
        // With 4 other pins, a 5th move that needs a pin fails and changes nothing.
        let mut full = Settings::default();
        for name in ["a", "b", "c", "d"] {
            full.factory_pins.push(format!("C:/work/{name}"));
        }
        let err = move_home_pc(&mut full, &root, "PC-B", "PC-A").unwrap_err();
        assert!(err.contains("4 factories max"), "{err}");
        assert!(full.factory_home_pc.is_empty());
        assert_eq!(full.factory_pins.len(), 4);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn home_pc_for_root_uses_override_then_usage_default() {
        let base = temp_dir("homepc");
        let app = base.join("app");
        fs::create_dir_all(&app).unwrap();
        let root = root_text(&app);
        let mut settings = Settings::default();
        let uses = vec![UsageRow {
            ts: 5_000,
            dir_root: root.clone(),
            chat: "c1".into(),
            prompt_tokens: 60_000,
            ..Default::default()
        }];
        let peers = vec![PcUse {
            pc: "PC-B".into(),
            prompt_tokens: 10,
            last_used: 9_000,
        }];
        assert_eq!(
            home_pc_for_root(&settings, &root, "PC-A", &uses, &peers),
            "PC-B"
        );
        set_home_pc(&mut settings, &root, "PC-C").unwrap();
        assert_eq!(
            home_pc_for_root(&settings, &root, "PC-A", &uses, &peers),
            "PC-C"
        );
        assert!(!this_pc(&Settings::default()).is_empty());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn factory_actions_are_limited_to_run_stop_lease_open() {
        for action in ["run", "stop", "lease", "open", " RUN "] {
            assert!(valid_factory_action(action).is_ok());
        }
        for bad in ["settings", "account", "model", "shell", "exec", ""] {
            let err = valid_factory_action(bad).unwrap_err();
            assert!(err.contains("run, stop, lease, open"), "{err}");
        }
    }
}

#[cfg(test)]
mod factory_action_tests {
    use super::*;
    use crate::peers;
    use crate::util::now_ms;
    use serde_json::json;
    use std::collections::HashMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicI64};
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};

    const KEY: [u8; 32] = [7u8; 32];

    fn test_control() -> Arc<Control> {
        let (out_tx, _out_rx) = mpsc::channel::<Outbound>();
        Arc::new(Control {
            token: "test-token".into(),
            inner: Mutex::new(Inner::default()),
            out_tx: Mutex::new(out_tx),
            outbound_retry: Mutex::new(Vec::new()),
            retry_signal: Arc::new(RetrySignal::new()),
            pairing: Mutex::new(None),
            nonces: Mutex::new(peers::NonceCache::new()),
            build_inflight: AtomicBool::new(false),
            build_last_ms: AtomicI64::new(0),
            build_idle: AtomicBool::new(false),
            build_step_lock: Mutex::new(()),
            a2a_inflight: AtomicBool::new(false),
            a2a_last_ms: AtomicI64::new(0),
            plan_block: AtomicBool::new(false),
            task_board_sync_ms: AtomicI64::new(0),
            claims_replayed: AtomicBool::new(false),
            threads_cache: Mutex::new(None),
            live: LiveDoor::new(),
            tick_wake: Mutex::new(None),
            tick_pending: AtomicBool::new(false),
        })
    }

    fn with_temp_home<R>(tag: &str, f: impl FnOnce(&Path) -> R) -> R {
        let _guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!(
            "bd_factory_action_{}_{}_{}",
            tag,
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var_os("BUFFDECK_HOME");
        // SAFETY: serialized by TEST_ENV_LOCK and restored below.
        unsafe { std::env::set_var("BUFFDECK_HOME", &dir) };
        let out = f(&dir);
        match prev {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_HOME", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_HOME") },
        }
        let _ = fs::remove_dir_all(&dir);
        out
    }

    fn save_peer(name: &str, trust: peers::TrustLevel) {
        let mut list = peers::load_peers();
        peers::upsert_peer(
            &mut list,
            peers::Peer {
                name: name.to_string(),
                key_hex: peers::key_to_hex(&KEY),
                trust,
                paired_at: 1,
                ..Default::default()
            },
        );
        peers::save_peers(&list).unwrap();
    }

    fn signed_headers(
        peer: &str,
        path: &str,
        ts: i64,
        nonce: &str,
        body: &str,
    ) -> HashMap<String, String> {
        let sig = peers::sign(&KEY, "POST", path, ts, nonce, body.as_bytes());
        let mut h = HashMap::new();
        h.insert("x-buffdeck-peer".into(), peer.to_string());
        h.insert("x-buffdeck-ts".into(), ts.to_string());
        h.insert("x-buffdeck-nonce".into(), nonce.to_string());
        h.insert("x-buffdeck-sig".into(), sig);
        h
    }

    #[test]
    fn factory_action_handler_requires_trust_and_limits_actions() {
        with_temp_home("trust", |_home| {
            let ctl = test_control();
            let base = std::env::temp_dir().join(format!("bd_fa_root_{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let root = folder::directory_of(&base)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            save_peer("PC-B", peers::TrustLevel::Messages);
            let body = json!({"root": root, "action": "lease"}).to_string();
            let out = ctl.handle_remote_factory_action("PC-B", &body);
            assert_eq!(out["ok"], json!(false), "{out}");
            assert_eq!(out["forbidden"], json!(true), "{out}");
            save_peer("PC-B", peers::TrustLevel::Agent);
            let out = ctl.handle_remote_factory_action("PC-B", &body);
            assert_eq!(out["ok"], json!(true), "{out}");
            for bad in ["settings", "account", "model", "shell"] {
                let body = json!({"root": root, "action": bad}).to_string();
                let out = ctl.handle_remote_factory_action("PC-B", &body);
                assert_eq!(out["ok"], json!(false), "{bad}: {out}");
                assert!(
                    out["error"]
                        .as_str()
                        .unwrap_or("")
                        .contains("run, stop, lease, open"),
                    "{bad}: {out}"
                );
            }
            let empty = ctl.handle_remote_factory_action(
                "PC-B",
                &json!({"root": "", "action": "run"}).to_string(),
            );
            assert_eq!(empty["ok"], json!(false), "{empty}");
            let missing = ctl.handle_remote_factory_action(
                "PC-B",
                &json!({"root": "/no/such/folder", "action": "run"}).to_string(),
            );
            assert_eq!(missing["ok"], json!(false), "{missing}");
            let bad_json = ctl.handle_remote_factory_action("PC-B", "not json");
            assert_eq!(bad_json["ok"], json!(false), "{bad_json}");
            let _ = fs::remove_dir_all(&base);
        });
    }

    #[test]
    fn lease_is_required_before_run_and_stop_releases_it() {
        with_temp_home("lease", |_home| {
            let ctl = test_control();
            let base = std::env::temp_dir().join(format!("bd_fa_lease_{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let root = folder::directory_of(&base)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            save_peer("PC-B", peers::TrustLevel::Control);
            let run = json!({"root": root, "action": "run"}).to_string();
            let out = ctl.handle_remote_factory_action("PC-B", &run);
            assert_eq!(out["ok"], json!(false), "{out}");
            assert!(
                out["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("lease required before run"),
                "{out}"
            );
            let lease = ctl.handle_remote_factory_action(
                "PC-B",
                &json!({"root": root, "action": "lease"}).to_string(),
            );
            assert_eq!(lease["ok"], json!(true), "{lease}");
            assert!(lease["expires_at"].as_i64().unwrap_or(0) > now_ms());
            let out = ctl.handle_remote_factory_action("PC-B", &run);
            assert_eq!(out["ok"], json!(true), "{out}");
            assert_eq!(out["action"], json!("run"));
            let cmds = ctl.take_factory_commands();
            assert_eq!(cmds.len(), 1);
            assert_eq!(cmds[0].action, "run");
            assert_eq!(cmds[0].peer, "PC-B");
            assert!(ctl.take_factory_commands().is_empty());
            // Open needs no lease.
            let open = ctl.handle_remote_factory_action(
                "PC-B",
                &json!({"root": root, "action": "open"}).to_string(),
            );
            assert_eq!(open["ok"], json!(true), "{open}");
            let cmds = ctl.take_factory_commands();
            assert_eq!(cmds.len(), 1);
            assert_eq!(cmds[0].action, "open");
            // Stop releases the lease; a later run is refused again.
            let stop = ctl.handle_remote_factory_action(
                "PC-B",
                &json!({"root": root, "action": "stop"}).to_string(),
            );
            assert_eq!(stop["ok"], json!(true), "{stop}");
            let _ = ctl.take_factory_commands();
            let out = ctl.handle_remote_factory_action("PC-B", &run);
            assert_eq!(out["ok"], json!(false), "{out}");
            assert!(
                out["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("lease required before run"),
                "{out}"
            );
            let _ = fs::remove_dir_all(&base);
        });
    }

    #[test]
    fn fleet_route_checks_trust_and_rate_limit_for_factory_action() {
        with_temp_home("route", |_home| {
            let ctl = test_control();
            let base = std::env::temp_dir().join(format!("bd_fa_route_{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let root = folder::directory_of(&base)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            let body = json!({"root": root, "action": "lease"}).to_string();
            save_peer("PC-B", peers::TrustLevel::Messages);
            let ts = now_ms();
            let h = signed_headers("PC-B", "/factory-action", ts, "fa-1", &body);
            let (st, out) = ctl.handle_fleet_post("/factory-action", &h, &body);
            assert_eq!(st, 403, "{out}");
            assert_eq!(out["forbidden"], json!(true), "{out}");
            save_peer("PC-B", peers::TrustLevel::Agent);
            let h = signed_headers("PC-B", "/factory-action", ts, "fa-2", &body);
            let (st, out) = ctl.handle_fleet_post("/factory-action", &h, &body);
            assert_eq!(st, 200, "{out}");
            assert_eq!(out["ok"], json!(true), "{out}");
            // The per-peer admin bucket is full: 429 and no lease change.
            let body = json!({"root": root, "action": "stop"}).to_string();
            {
                let mut g = ctl.inner.lock().unwrap();
                g.worker_admin_rate
                    .insert("PC-B".into(), vec![now_ms(); REMOTE_WORKER_ADMIN_PER_MIN]);
            }
            let h = signed_headers("PC-B", "/factory-action", ts, "fa-3", &body);
            let (st, out) = ctl.handle_fleet_post("/factory-action", &h, &body);
            assert_eq!(st, 429, "{out}");
            assert_eq!(out["rate_limited"], json!(true), "{out}");
            let _ = fs::remove_dir_all(&base);
        });
    }

    #[test]
    fn send_factory_action_makes_one_signed_call_per_move() {
        with_temp_home("onecall", |_home| {
            let ctl = test_control();
            let base = std::env::temp_dir().join(format!("bd_fa_onecall_{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let root = folder::directory_of(&base)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            save_peer("PC-B", peers::TrustLevel::Control);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap().to_string();
            let (tx, rx) = mpsc::channel::<(String, usize)>();
            let handle = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = "{\"ok\":true,\"action\":\"run\"}";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                drop(stream);
                listener.set_nonblocking(true).unwrap();
                let mut extra = 0usize;
                let deadline = Instant::now() + Duration::from_millis(250);
                while Instant::now() < deadline {
                    match listener.accept() {
                        Ok(_) => extra += 1,
                        Err(_) => thread::sleep(Duration::from_millis(10)),
                    }
                }
                let _ = tx.send((req, extra));
            });
            let routes = Routes {
                pc_name: "PC-A".into(),
                local_ip: "127.0.0.1".into(),
                fleet_port: 1,
                sharing: true,
                peers: vec![RoutePeer {
                    addr,
                    name: "PC-B".into(),
                    hostname: "PC-B".into(),
                    ok: true,
                    accounts: Vec::new(),
                }],
                ..Routes::default()
            };
            ctl.set_routes(routes);
            let out = ctl.send_factory_action("PC-B", &root, "run");
            assert_eq!(out["ok"], json!(true), "{out}");
            let (req, extra) = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            handle.join().unwrap();
            assert!(req.starts_with("POST /factory-action HTTP/1.1"), "{req}");
            assert!(req.contains("\"action\":\"run\""), "{req}");
            assert_eq!(
                extra, 0,
                "one move sends one signed call, got extra {extra}"
            );
            let _ = fs::remove_dir_all(&base);
        });
    }

    #[test]
    fn offline_send_waits_without_silent_move_and_bad_action_never_sends() {
        with_temp_home("offline", |_home| {
            let ctl = test_control();
            let base = std::env::temp_dir().join(format!("bd_fa_offline_{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            let root = folder::directory_of(&base)
                .unwrap()
                .root
                .to_string_lossy()
                .to_string();
            save_peer("PC-B", peers::TrustLevel::Control);
            let out = ctl.send_factory_action("PC-B", &root, "run");
            assert_eq!(out["ok"], json!(false), "{out}");
            assert!(
                out["error"].as_str().unwrap_or("").contains("offline"),
                "{out}"
            );
            assert!(
                read_lease(Path::new(&root)).is_none(),
                "offline PC must not run locally"
            );
            let bad = ctl.send_factory_action("PC-B", &root, "settings");
            assert_eq!(bad["ok"], json!(false), "{bad}");
            assert!(
                bad["error"]
                    .as_str()
                    .unwrap_or("")
                    .contains("run, stop, lease, open"),
                "{bad}"
            );
            let _ = fs::remove_dir_all(&base);
        });
    }
}
