//! BUFFDECK-FINISH waves D and E: measured night evidence and placement.
//!
//! `events` is the versioned local event journal (§5); `metrics` is the pure
//! interval, work-time, trend, quota forecast and review-cursor layer;
//! `placement` is the §3 routing/lease layer; `evidence` is the §7 manifest;
//! `collaboration` is the §6 message and map correlation layer.
//! Nothing here calls a model, opens a port or writes outside a journal path
//! the caller gives. Existing dashboard schema 1 stays unchanged.

pub mod collaboration;
pub mod events;
pub mod evidence;
pub mod history;
pub mod inbox;
pub mod metrics;
pub mod placement;
pub mod review;

#[cfg(test)]
pub mod fixtures;
