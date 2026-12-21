//! Pairing offers, request signing, nonce replay cache and trust levels.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::crypto::{
    constant_time_eq, hex, hmac_sha256, hmac_sha256_hex, random_bytes, sha256, unhex,
};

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
