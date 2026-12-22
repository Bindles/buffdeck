//! Helper CLI for `buffdeck-msg` (the `buffdeck msg ...` entry point).
//!
//! Reads the loopback control port and token from `ctl.env` and talks to the
//! running BuffDeck app over HTTP JSON. This lives apart from the router in
//! `control.rs`. Commands are split by family: the `dispatch` submodule is the
//! router for commands that go through the control port (its slices live in
//! `bus`, `task`, `build`, `mail`, and `autonomy`, which also holds the
//! `night_cli` helpers; shared pieces are in `common` and `help`). Commands
//! that work with BuffDeck closed (`queue`, `team`, `code`, `flow`, `workflow`,
//! `mesh`, `worker`, `tool`) live in their own submodules.

mod autonomy;
mod build;
mod bus;
mod code;
mod common;
mod dispatch;
mod flow;
mod freecode;
mod help;
mod mail;
mod mesh;
mod one;
mod queue;
mod task;
mod team;
mod tool;
mod worker;
mod workflow;

pub use dispatch::cli;
