//! Native agent2agent (`a2a`) mailbox integration.
//!
//! The mailbox is plain git files (`messages/`, `receipts/`, `notes/`). Reading
//! them directly is fast, offline, and needs no process spawn. Writes go
//! through the `a2a` CLI so git commits, hub mode, locks, and retries stay
//! exactly the same as an agent at a shell.

mod build_bridge;
mod cli;
mod hub;
mod load;
mod parse;
mod read;
mod types;
mod work;

#[cfg(test)]
mod tests;

// Public API (same paths as before this split): only `pub` items are
// re-exported; helpers shared between the submodules stay `pub(super)`.
pub use build_bridge::*;
pub use cli::*;
pub use hub::*;
pub use load::*;
pub use parse::*;
pub use types::*;
pub use work::*;
