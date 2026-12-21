//! Per-turn project snapshots and inverse restore (DP7).
//!
//! Before BuffDeck types a prompt into a chat from CHAT mode or the prompt
//! queue, it can save a capped snapshot of the project's git-listed files under
//! `<buffdeck_home>/turn_snapshots/`. After the turn ends, changed files are
//! listed against the snapshot. UNDO TURN restores a file only when the bytes
//! on disk still match the turn's result; binary, conflicted, oversized and
//! manually changed files are skipped, never forced. Restore is per-file atomic
//! write/remove and never runs `git reset`, `git checkout`, or `git clean`.
//!
//! Layout: `types` (limits, records, reports, UI state, send action), `util`
//! (hashing, text checks, path guards), `git` (git file and conflict queries),
//! `store` (snapshot folder, manifest and blob I/O, pruning), `capture`
//! (baseline capture), `finalize` (turn-end diff and result caps), `undo`
//! (UNDO TURN restore), and `tests`.

mod capture;
mod finalize;
mod git;
mod store;
mod types;
mod undo;
mod util;

#[cfg(test)]
mod tests;

// Public API (same paths as before this split): only `pub` items are
// re-exported; helpers shared between submodules stay `pub(super)`.
pub use capture::*;
pub use finalize::*;
// `store_dir` is part of the public snapshot API but no other module calls it;
// the re-export keeps the old `snapshots::store_dir` path.
#[allow(unused_imports)]
pub use store::*;
pub use types::*;
pub use undo::*;
