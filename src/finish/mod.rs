//! BUFFDECK-FINISH waves D and E1: measured night evidence and placement.
//!
//! `events` is the versioned local event journal (§5); `metrics` is the pure
//! interval, work-time, trend, quota forecast and review-cursor layer;
//! `placement` is the §3 routing/lease layer. Nothing here calls a model,
//! opens a port or writes outside a journal path the caller gives. Existing
//! dashboard schema 1 stays unchanged.

#![allow(dead_code)] // waves D and E1 are compiled ahead of their app wiring

pub mod events;
pub mod metrics;
pub mod placement;

#[cfg(test)]
pub mod fixtures;
