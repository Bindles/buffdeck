//! Background scan engine for history and desktop data.
//!
//! The UI thread never reads chat folders or SQLite databases. It sends scan
//! requests to one worker thread and swaps `Arc` values when a newer result is
//! ready. Chat folders are re-parsed only when one of their files changed, and a
//! desktop project database is opened again only when its file (or `-wal` file)
//! changed.

mod chat;
mod engine;
mod sig;
#[cfg(test)]
mod tests;

pub use chat::{ChatCache, scan_history_cached};
pub use engine::{LiveQuery, ScanEngine, ScanOutput, ScanRequest};
#[allow(unused_imports)]
pub use sig::{ChatSig, FileSig};
