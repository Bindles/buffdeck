//! Autonomous mode: one switch for the hands-free pipeline (brain, away
//! ticks, auto-dispatch, build step, a2a import) plus the kanban task board.
//!
//! The pure helpers here group tasks into board columns and describe what the
//! mode is doing or waiting for. `AppView` methods live in `runtime` and own
//! the runtime switch; the app builds the JSON status from these helpers.
//!
//! Layout: `schedule` (window decisions), `limits` (daily dispatch ledger and
//! caps), `runtime` (`AppView` switch/status/digest methods), `board` (columns
//! and classification), `remote` (cross-PC task events and cache), `view`
//! (merged board entries, filters, blockers, next step), `digest`
//! (`AUTONOMY.md`), `recovery` (capped auto-recovery), and `tests`.

mod board;
mod digest;
mod limits;
mod recovery;
mod remote;
mod runtime;
mod schedule;
mod view;

#[cfg(test)]
mod tests;

pub use board::*;
pub use digest::*;
pub use limits::*;
pub use recovery::*;
pub use remote::*;
pub use schedule::*;
pub use view::*;
