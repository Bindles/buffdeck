//! Per-peer pairing, HMAC-SHA256 request signing, replay protection, and key
//! storage for LAN messages (ROADMAP item 7).
//!
//! Keys live in `<buffdeck_home>/peers.json` with mode 0600, never in
//! `settings.json` or logs. Every `/msg` and `/msg-reply` request from a paired
//! peer carries a signature over method, path, timestamp, nonce, and body.

mod auth;
mod crypto;
mod store;
#[cfg(test)]
mod tests;

pub use auth::*;
pub use crypto::*;
pub use store::*;
