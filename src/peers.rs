//! Per-peer pairing, HMAC-SHA256 request signing, replay protection, and key
//! storage for LAN messages (ROADMAP item 7).
//!
//! Keys live in `<buffdeck_home>/peers.json` with mode 0600, never in
//! `settings.json` or logs. Every `/msg` and `/msg-reply` request from a paired
//! peer carries a signature over method, path, timestamp, nonce, and body.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ SHA-256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 of `data` (FIPS 180-4).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&sha256(data))
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

pub fn hmac_sha256_hex(key: &[u8], data: &[u8]) -> String {
    hex(&hmac_sha256(key, data))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    let bytes = s.as_bytes();
    for pair in bytes.as_chunks::<2>().0 {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push((hi * 16 + lo) as u8);
    }
    Some(out)
}

/// Compare two byte strings without an early exit on the first difference.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ------------------------------------------------------------------ random

/// A fresh random 256-bit key.
pub fn random_key() -> [u8; 32] {
    let r = random_bytes(32);
    let mut key = [0u8; 32];
    key.copy_from_slice(&r[..32]);
    key
}

/// `n` random bytes from `/dev/urandom`, with a time/PID fallback.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    if let Ok(mut f) = fs::File::open("/dev/urandom")
        && f.read_exact(&mut buf).is_ok()
    {
        return buf;
    }
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15)
        ^ ((std::process::id() as u64) << 32)
        ^ 0x2545f4914f6cdd1d;
    for b in &mut buf {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *b = (state >> 24) as u8;
    }
    buf
}

// ------------------------------------------------------------------ pairing

/// A one-time pairing offer: a 6-digit code shown on this PC, a random secret
/// kept locally, and a short expiry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub code: String,
    pub secret: [u8; 32],
    pub expires_at: i64,
}

/// Pairing codes stay valid for 5 minutes.
pub const PAIRING_TTL_MS: i64 = 5 * 60 * 1000;

pub fn new_pairing(now_ms: i64) -> Pairing {
    let r = random_bytes(36);
    let mut secret = [0u8; 32];
    secret.copy_from_slice(&r[..32]);
    let n = u32::from_be_bytes([r[32], r[33], r[34], r[35]]) % 1_000_000;
    Pairing {
        code: format!("{:06}", n),
        secret,
        expires_at: now_ms + PAIRING_TTL_MS,
    }
}

/// True when `code` matches the offer and the offer has not expired.
pub fn verify_code(p: &Pairing, code: &str, now_ms: i64) -> bool {
    if now_ms > p.expires_at {
        return false;
    }
    constant_time_eq(p.code.as_bytes(), code.trim().as_bytes())
}

/// Derive the 256-bit per-peer key from the pairing secret and the code.
pub fn derive_key(secret: &[u8; 32], code: &str) -> [u8; 32] {
    hmac_sha256(secret, code.trim().as_bytes())
}

pub fn key_to_hex(key: &[u8; 32]) -> String {
    hex(key)
}

pub fn key_from_hex(s: &str) -> Option<[u8; 32]> {
    let bytes = unhex(s)?;
    if bytes.len() != 32 {
        return None;
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    Some(key)
}

/// Key derived from an old shared `msg_key` value, for one-time migration.
pub fn legacy_key(msg_key: &str) -> [u8; 32] {
    sha256(msg_key.as_bytes())
}

// ------------------------------------------------------------------ signing

/// Why a signed request was refused. Each maps to HTTP 403 with a clear reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthError {
    MissingSignature,
    BadSignature,
    StaleTimestamp,
    ReusedNonce,
}

impl AuthError {
    pub fn as_str(self) -> &'static str {
        match self {
            AuthError::MissingSignature => "missing signature",
            AuthError::BadSignature => "bad signature",
            AuthError::StaleTimestamp => "stale timestamp",
            AuthError::ReusedNonce => "reused nonce",
        }
    }
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Requests with a timestamp more than 60 s from local time are refused.
pub const MAX_CLOCK_SKEW_MS: i64 = 60_000;
/// Nonces are remembered for 2 minutes.
pub const NONCE_TTL_MS: i64 = 120_000;

fn canonical(method: &str, path: &str, timestamp_ms: i64, nonce: &str) -> String {
    format!(
        "{}\n{}\n{}\n{}\n",
        method.to_ascii_uppercase(),
        path,
        timestamp_ms,
        nonce
    )
}

/// Sign a request: hex(HMAC-SHA256(key, "<METHOD>\n<path>\n<timestamp>\n<nonce>\n" + body)).
pub fn sign(
    key: &[u8; 32],
    method: &str,
    path: &str,
    timestamp_ms: i64,
    nonce: &str,
    body: &[u8],
) -> String {
    let mut data = canonical(method, path, timestamp_ms, nonce).into_bytes();
    data.extend_from_slice(body);
    hmac_sha256_hex(key, &data)
}

/// Nonces seen in the last 2 minutes.
#[derive(Clone, Debug, Default)]
pub struct NonceCache {
    seen: HashMap<String, i64>,
}

impl NonceCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Prune expired nonces, then record `nonce`. Returns false when the nonce
    /// was already used inside the 2-minute window.
    pub fn check_and_insert(&mut self, nonce: &str, now_ms: i64) -> bool {
        self.seen.retain(|_, expires| *expires > now_ms);
        if self.seen.contains_key(nonce) {
            return false;
        }
        self.seen.insert(nonce.to_string(), now_ms + NONCE_TTL_MS);
        true
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.seen.len()
    }
}

/// Verify a signed request. Checks run in this order: missing signature, stale
/// timestamp, bad signature, reused nonce. A request with a bad signature does
/// not consume its nonce; a valid request does.
#[allow(clippy::too_many_arguments)]
pub fn verify_request(
    key: &[u8; 32],
    method: &str,
    path: &str,
    timestamp_ms: i64,
    nonce: &str,
    body: &[u8],
    signature: &str,
    now_ms: i64,
    nonces: &mut NonceCache,
) -> Result<(), AuthError> {
    let signature = signature.trim();
    if signature.is_empty() {
        return Err(AuthError::MissingSignature);
    }
    if (now_ms - timestamp_ms).abs() > MAX_CLOCK_SKEW_MS {
        return Err(AuthError::StaleTimestamp);
    }
    let expected = sign(key, method, path, timestamp_ms, nonce, body);
    if !constant_time_eq(expected.as_bytes(), signature.as_bytes()) {
        return Err(AuthError::BadSignature);
    }
    if !nonces.check_and_insert(nonce, now_ms) {
        return Err(AuthError::ReusedNonce);
    }
    Ok(())
}

// ------------------------------------------------------------------ peers

/// What a paired peer may do (item 27 adds remote control).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrustLevel {
    #[serde(rename = "status")]
    StatusOnly,
    /// Passive only: mail and bus, never chat prompts.
    #[default]
    Messages,
    /// May send `/msg` prompts, bus, mail and coordinator leases.
    Agent,
    /// May also send approved `/ctl-action` requests.
    Control,
}

impl TrustLevel {
    /// Short label for the trust level (CONFIG → FLEET; used by remote actions).
    pub fn as_str(self) -> &'static str {
        match self {
            TrustLevel::StatusOnly => "status only",
            TrustLevel::Messages => "messages",
            TrustLevel::Agent => "agent",
            TrustLevel::Control => "control",
        }
    }

    /// True when this peer may type prompts into local chats (`/msg` and
    /// `/msg-file`) and publish coordinator leases. `messages` trust is
    /// passive only (mail and bus).
    pub fn allows_chat(self) -> bool {
        matches!(self, TrustLevel::Agent | TrustLevel::Control)
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "bd_peers_test_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        // 56-byte message: padding needs a second block.
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn hmac_sha256_rfc4231_vector() {
        assert_eq!(
            hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Key longer than the 64-byte block is hashed first (RFC 4231 case 6).
        let key = [0xaa; 131];
        assert_eq!(
            hmac_sha256_hex(
                &key,
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            ),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn sign_and_verify_valid_request() {
        let key = [7u8; 32];
        let now = 1_700_000_000_000i64;
        let sig = sign(&key, "POST", "/msg", now, "n1", b"{\"text\":\"hi\"}");
        let mut nonces = NonceCache::new();
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"{\"text\":\"hi\"}",
                &sig,
                now + 1000,
                &mut nonces
            ),
            Ok(())
        );
        // Method case does not matter.
        let sig_lower = sign(&key, "post", "/msg", now, "n2", b"x");
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n2",
                b"x",
                &sig_lower,
                now,
                &mut nonces
            ),
            Ok(())
        );
    }

    #[test]
    fn verify_rejects_bad_requests() {
        let key = [7u8; 32];
        let other = [8u8; 32];
        let now = 1_700_000_000_000i64;
        let sig = sign(&key, "POST", "/msg", now, "n1", b"body");
        let mut nonces = NonceCache::new();

        // Missing signature.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                "  ",
                now,
                &mut nonces
            ),
            Err(AuthError::MissingSignature)
        );
        // Stale timestamp (more than 60 s off, both directions).
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                &sig,
                now + MAX_CLOCK_SKEW_MS + 1,
                &mut nonces
            ),
            Err(AuthError::StaleTimestamp)
        );
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                &sig,
                now - MAX_CLOCK_SKEW_MS - 1,
                &mut nonces
            ),
            Err(AuthError::StaleTimestamp)
        );
        // Changed body.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"other",
                &sig,
                now,
                &mut nonces
            ),
            Err(AuthError::BadSignature)
        );
        // Changed path.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg-reply",
                now,
                "n1",
                b"body",
                &sig,
                now,
                &mut nonces
            ),
            Err(AuthError::BadSignature)
        );
        // Wrong key.
        assert_eq!(
            verify_request(
                &other,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                &sig,
                now,
                &mut nonces
            ),
            Err(AuthError::BadSignature)
        );
        // None of the failed checks consumed the nonce: the valid request passes.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                &sig,
                now,
                &mut nonces
            ),
            Ok(())
        );
        // Replay of the same nonce fails.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"body",
                &sig,
                now,
                &mut nonces
            ),
            Err(AuthError::ReusedNonce)
        );
    }

    #[test]
    fn nonce_expires_after_two_minutes() {
        let key = [3u8; 32];
        let now = 1_700_000_000_000i64;
        let sig = sign(&key, "POST", "/msg", now, "n1", b"b");
        let mut nonces = NonceCache::new();
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"b",
                &sig,
                now,
                &mut nonces
            ),
            Ok(())
        );
        // Inside the 2-minute window (and inside the 60 s clock skew) a replay fails.
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                now,
                "n1",
                b"b",
                &sig,
                now + 30_000,
                &mut nonces
            ),
            Err(AuthError::ReusedNonce)
        );
        // After the window the same nonce is accepted again with a fresh signature.
        let later = now + NONCE_TTL_MS;
        let sig2 = sign(&key, "POST", "/msg", later, "n1", b"b");
        assert_eq!(
            verify_request(
                &key,
                "POST",
                "/msg",
                later,
                "n1",
                b"b",
                &sig2,
                later,
                &mut nonces
            ),
            Ok(())
        );
        assert_eq!(nonces.len(), 1);
        // check_and_insert prunes expired entries.
        let mut c = NonceCache::new();
        assert!(c.check_and_insert("a", now));
        assert!(!c.check_and_insert("a", now + NONCE_TTL_MS - 1));
        assert!(c.check_and_insert("a", now + NONCE_TTL_MS));
    }

    #[test]
    fn pairing_code_verify_and_expiry() {
        let now = 1_700_000_000_000i64;
        let p = new_pairing(now);
        assert_eq!(p.code.len(), 6);
        assert!(p.code.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(p.expires_at, now + PAIRING_TTL_MS);
        assert!(verify_code(&p, &p.code, now));
        assert!(verify_code(&p, &format!(" {} ", p.code), now));
        assert!(!verify_code(&p, "000000", now) || p.code == "000000");
        let wrong = if p.code == "000000" {
            "000001"
        } else {
            "000000"
        };
        assert!(!verify_code(&p, wrong, now));
        assert!(!verify_code(&p, &p.code, p.expires_at + 1));
        // Two offers are different with overwhelming probability.
        let q = new_pairing(now);
        assert_ne!(p.secret, q.secret);
        // Both sides derive the same key from the secret and code.
        let k1 = derive_key(&p.secret, &p.code);
        let k2 = derive_key(&p.secret, &p.code);
        assert_eq!(k1, k2);
        assert_ne!(k1, derive_key(&p.secret, wrong));
    }

    #[test]
    fn key_hex_roundtrip_and_legacy_key() {
        let key = [0xabu8; 32];
        let hex = key_to_hex(&key);
        assert_eq!(hex.len(), 64);
        assert_eq!(key_from_hex(&hex), Some(key));
        assert_eq!(key_from_hex("zz"), None);
        assert_eq!(key_from_hex("abcd"), None);
        assert_eq!(legacy_key("secret"), sha256(b"secret"));
        assert_eq!(legacy_key("secret"), legacy_key("secret"));
        assert_ne!(legacy_key("a"), legacy_key("b"));
    }

    #[test]
    fn peers_save_load_roundtrip_with_mode_0600() {
        let dir = temp_dir("store");
        let path = dir.join("peers.json");
        let peers = vec![
            Peer {
                name: "PC-B".into(),
                key_hex: key_to_hex(&[1u8; 32]),
                trust: TrustLevel::Messages,
                paired_at: 1000,
                ..Default::default()
            },
            Peer {
                name: "PC-C".into(),
                key_hex: key_to_hex(&[2u8; 32]),
                trust: TrustLevel::Control,
                paired_at: 2000,
                ..Default::default()
            },
        ];
        save_peers_to(&path, &peers).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "peers.json must be private");
        }
        let loaded = load_peers_from(&path);
        assert_eq!(loaded, peers);
        // No temp files left behind.
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["peers.json".to_string()]);
        // Missing and corrupt files load as an empty list.
        assert!(load_peers_from(&dir.join("missing.json")).is_empty());
        fs::write(&path, "not json").unwrap();
        assert!(load_peers_from(&path).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_trust_allows_chat_and_messages_does_not() {
        assert!(!TrustLevel::StatusOnly.allows_chat());
        assert!(!TrustLevel::Messages.allows_chat());
        assert!(TrustLevel::Agent.allows_chat());
        assert!(TrustLevel::Control.allows_chat());
        assert_eq!(TrustLevel::Agent.as_str(), "agent");
        // Old and new trust strings round-trip through JSON.
        assert_eq!(
            serde_json::to_string(&TrustLevel::Agent).unwrap(),
            "\"agent\""
        );
        assert_eq!(
            serde_json::from_str::<TrustLevel>("\"messages\"").unwrap(),
            TrustLevel::Messages
        );
        assert_eq!(
            serde_json::from_str::<TrustLevel>("\"agent\"").unwrap(),
            TrustLevel::Agent
        );
    }

    #[test]
    fn peer_lookup_upsert_and_remove() {
        let mut peers = vec![Peer {
            name: "PC-B".into(),
            key_hex: key_to_hex(&[1u8; 32]),
            trust: TrustLevel::StatusOnly,
            paired_at: 1,
            ..Default::default()
        }];
        assert!(find_peer(&peers, "pc-b").is_some());
        assert!(find_peer(&peers, "PC-C").is_none());
        assert_eq!(peer_key(&peers[0]), Some([1u8; 32]));
        upsert_peer(
            &mut peers,
            Peer {
                name: "pc-b".into(),
                key_hex: key_to_hex(&[9u8; 32]),
                trust: TrustLevel::Control,
                paired_at: 2,
                ..Default::default()
            },
        );
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].key_hex, key_to_hex(&[9u8; 32]));
        assert_eq!(peers[0].trust, TrustLevel::Control);
        upsert_peer(
            &mut peers,
            Peer {
                name: "PC-C".into(),
                key_hex: "bad".into(),
                trust: TrustLevel::Messages,
                paired_at: 3,
                ..Default::default()
            },
        );
        assert_eq!(peers.len(), 2);
        assert_eq!(peer_key(&peers[1]), None);
        assert!(remove_peer(&mut peers, "PC-B"));
        assert!(!remove_peer(&mut peers, "PC-B"));
        assert_eq!(peers.len(), 1);
        assert_eq!(TrustLevel::default(), TrustLevel::Messages);
        assert_eq!(TrustLevel::StatusOnly.as_str(), "status only");
    }

    #[test]
    fn trust_level_serde_names() {
        let p = Peer {
            name: "x".into(),
            key_hex: String::new(),
            trust: TrustLevel::StatusOnly,
            paired_at: 0,
            ..Default::default()
        };
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains("\"trust\":\"status\""), "{}", json);
        let back: Peer = serde_json::from_str(&json).unwrap();
        assert_eq!(back.trust, TrustLevel::StatusOnly);
        // Old peer rows without trust default to messages.
        let old: Peer = serde_json::from_str(r#"{"name":"y","key_hex":"00"}"#).unwrap();
        assert_eq!(old.trust, TrustLevel::Messages);
        assert!(!old.auto);
        assert!(old.beacon_id.is_empty());
    }

    #[test]
    fn old_peers_file_upgrades_messages_to_agent_once() {
        let dir = temp_dir("schema");
        let path = dir.join("peers.json");
        fs::create_dir_all(&dir).unwrap();
        // Version 0 file: messages peers get chat prompts back (agent).
        let old = r#"{"peers":[{"name":"PC-B","key_hex":"00","trust":"messages"},{"name":"PC-C","key_hex":"00","trust":"status"}]}"#;
        fs::write(&path, old).unwrap();
        let list = load_peers_from(&path);
        assert_eq!(list[0].trust, TrustLevel::Agent);
        assert_eq!(list[1].trust, TrustLevel::StatusOnly);
        // Saved files carry the schema, so a chosen `messages` stays passive.
        let saved = vec![Peer {
            name: "PC-D".into(),
            key_hex: "00".into(),
            trust: TrustLevel::Messages,
            ..Default::default()
        }];
        save_peers_to(&path, &saved).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains(&format!("\"trust_schema\": {}", TRUST_SCHEMA)),
            "{}",
            text
        );
        assert_eq!(load_peers_from(&path)[0].trust, TrustLevel::Messages);
        let _ = fs::remove_dir_all(&dir);
    }
}
