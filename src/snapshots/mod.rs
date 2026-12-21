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
//! Layout: `types` (public records, reports, UI state, send action), `limits`
//! (size-limit constants and `Limits`), `manifest` (internal manifest records
//! and serde defaults), `util` (hashing, text checks, path guards), `git` (git
//! file and conflict queries), `store` (snapshot folder, manifest and blob
//! I/O, pruning), `capture` (baseline capture), `finalize` (turn-end finalize)
//! and `diff` (turn-end diff scan), `undo` (UNDO TURN restore) and `restore`
//! (atomic restore write), and `tests`.

mod capture;
mod diff;
mod finalize;
mod git;
mod limits;
mod manifest;
mod restore;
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
// The size-limit constants are part of the public snapshot API but no other
// module calls them yet; the re-export keeps the old `snapshots::MAX_SNAPSHOT_*`
// paths.
#[allow(unused_imports)]
pub use limits::*;
// `store_dir` is part of the public snapshot API but no other module calls it;
// the re-export keeps the old `snapshots::store_dir` path.
#[allow(unused_imports)]
pub use store::*;
pub use types::*;
pub use undo::*;
