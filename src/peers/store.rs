//! Peer list storage in peers.json, lookup helpers and trust updates.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::auth::{TrustLevel, key_from_hex};

/// One paired PC: its name, 256-bit key (hex), trust level, and pairing time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub name: String,
    pub key_hex: String,
    #[serde(default)]
    pub trust: TrustLevel,
    #[serde(default)]
    pub paired_at: i64,
    /// True when this peer was paired automatically on the LAN (no code).
    #[serde(default)]
    pub auto: bool,
    /// Beacon id of the peer PC, when known (LAN auto-pair).
    #[serde(default)]
    pub beacon_id: String,
}

/// Trust schema version written to `peers.json`. Version 0 files predate the
/// `agent` trust level, when `messages` still allowed chat prompts.
pub const TRUST_SCHEMA: u8 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct PeersFile {
    #[serde(default)]
    peers: Vec<Peer>,
    #[serde(default)]
    trust_schema: u8,
}

pub fn peers_path() -> PathBuf {
    crate::config::buffdeck_home().join("peers.json")
}

/// Parsed peers cache, keyed by the file text so a change on disk is seen at
/// once and the FLEET screen (which reads peers several times per frame) does
/// not re-parse the file each time.
static PEERS_CACHE: crate::util::TextCache<Vec<Peer>> = crate::util::TextCache::new();

/// Load peers from `path`. A missing or corrupt file gives an empty list.
pub fn load_peers_from(path: &Path) -> Vec<Peer> {
    PEERS_CACHE.get(path, |text| {
        text.and_then(|t| serde_json::from_str::<PeersFile>(t).ok())
            .map(|mut f| {
                // Old files: `messages` also allowed chat prompts, so keep
                // those peers able to prompt until saved with the new schema.
                if f.trust_schema < TRUST_SCHEMA {
                    for p in &mut f.peers {
                        if p.trust == TrustLevel::Messages {
                            p.trust = TrustLevel::Agent;
                        }
                    }
                }
                f.peers
            })
            .unwrap_or_default()
    })
}

/// Save peers to `path` (atomic temp + rename, mode 0600).
pub fn save_peers_to(path: &Path, peers: &[Peer]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&PeersFile {
        peers: peers.to_vec(),
        trust_schema: TRUST_SCHEMA,
    })
    .map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut f = crate::platform::create_private(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        crate::platform::set_private(&tmp);
        fs::rename(&tmp, path)?;
        Ok(())
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

pub fn load_peers() -> Vec<Peer> {
    load_peers_from(&peers_path())
}

pub fn save_peers(peers: &[Peer]) -> Result<(), String> {
    save_peers_to(&peers_path(), peers)
}

/// Find a peer by name (case-insensitive).
pub fn find_peer<'a>(peers: &'a [Peer], name: &str) -> Option<&'a Peer> {
    let name = name.trim();
    peers.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

/// Add `peer`, replacing an existing peer with the same name (case-insensitive).
pub fn upsert_peer(peers: &mut Vec<Peer>, peer: Peer) {
    if let Some(existing) = peers
        .iter_mut()
        .find(|p| p.name.eq_ignore_ascii_case(&peer.name))
    {
        *existing = peer;
    } else {
        peers.push(peer);
    }
}

/// Remove a peer by name (case-insensitive). Returns true when one was removed.
pub fn remove_peer(peers: &mut Vec<Peer>, name: &str) -> bool {
    let before = peers.len();
    peers.retain(|p| !p.name.eq_ignore_ascii_case(name.trim()));
    peers.len() != before
}

/// The 256-bit key of a peer, when its stored hex is valid.
pub fn peer_key(peer: &Peer) -> Option<[u8; 32]> {
    key_from_hex(&peer.key_hex)
}

/// Change the trust level of a paired peer (case-insensitive name). Saves peers.json.
pub fn set_trust(name: &str, trust: TrustLevel) -> Result<(), String> {
    let name = name.trim();
    let mut list = load_peers();
    let Some(peer) = list.iter_mut().find(|p| p.name.eq_ignore_ascii_case(name)) else {
        return Err(format!("unknown peer {}", name));
    };
    peer.trust = trust;
    save_peers(&list)
}
