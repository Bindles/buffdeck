//! Provider slots: the 8-slot multi-agent registry.
//!
//! This module owns only pure types, caps, warnings, slot defaults, and
//! launch decisions. It never reads token files, never calls a provider API,
//! and never starts a process. The app passes detection/launch specs to the
//! PTY layer. Tests pass fake PATH folders and temporary homes.

pub mod antigravity;
pub mod byok;
pub mod freebuff;
pub mod hermes_acp;
pub mod junie;
pub mod kilo;
pub mod opencode;

mod caps;
mod consts;
mod ids;
mod launch;
mod presets;
mod slots;

#[cfg(test)]
mod tests;

pub use caps::*;
pub use consts::*;
pub use ids::*;
pub use launch::*;
pub use presets::*;
pub use slots::*;
