//! Agent-to-agent messages between BuffDeck agents (accounts on this PC and PCs on the LAN).
//!
//! Cost model: messages are local HTTP JSON on loopback/LAN, delivered as one prompt line
//! into the target terminal tab. Nothing calls an LLM to route a message. `ask` blocks in
//! the sender's shell tool call until the reply arrives, and a reply is taken from the
//! receiving agent's last answer when its turn ends, so no extra turn is needed.

use crate::config::{self, MAX_PROFILES};
use crate::log::bd_log;
use crate::mailbox::{self, Delivery, DeliveryState};
use crate::peers;
use crate::threads;
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub const HELPER_NAME: &str = "buffdeck-msg";
pub const MAX_MESSAGE_CHARS: usize = 2000;
pub const MAX_REPLY_CHARS: usize = 4000;
pub const AUTO_REPLY_CHARS: usize = 1200;
pub const DEFAULT_TIMEOUT_SECS: u64 = 180;
pub const MAX_TIMEOUT_SECS: u64 = 900;

/// Keep the last N dropped messages for the pending/dropped messages view.
const MAX_DROPPED: usize = 20;
/// Keep the last N resolved messages in the saved message log (`messages.json`).
const MAX_LOG: usize = 100;
/// Loop guard: max pending messages to one target at the same time.
const MAX_PENDING_PER_TARGET: usize = 8;
/// Preview length (in characters) of a message row.
const PREVIEW_CHARS: usize = 72;
/// Most remote `/msg` prompts accepted from one peer per minute.
pub const REMOTE_MSG_PER_MIN: usize = 10;
/// Most remote `/task-assign` requests accepted from one peer per minute.
pub const REMOTE_TASK_PER_MIN: usize = 10;
/// Most remote `/worker-send` jobs accepted from one peer per minute.
pub const REMOTE_WORKER_PER_MIN: usize = 20;
/// Most remote worker admin requests (status/cancel) accepted per peer per minute.
pub const REMOTE_WORKER_ADMIN_PER_MIN: usize = 30;
/// Newest jobs returned by a remote worker status snapshot.
const REMOTE_WORKER_LIST_MAX: usize = 20;
/// Longest prompt preview returned by a remote worker status snapshot.
const REMOTE_WORKER_PREVIEW_CHARS: usize = 200;
/// How long task dispatch stays off an account after a quota error (15 min).
pub const QUOTA_PAUSE_MS: i64 = 15 * 60 * 1000;

mod actions;
mod builds;
mod bus;
mod claims;
mod delivery;
mod helper;
mod http;
mod live;
mod messages;
mod pairing;
pub(crate) mod remote;
mod runtime;
mod state;
mod targets;
mod tasks;
#[cfg(test)]
mod tests;
mod types;
mod util;

pub(crate) use actions::*;
pub(crate) use delivery::*;
pub(crate) use helper::*;
pub(crate) use http::*;
pub use http::{read_http_request_with, write_http};
pub(crate) use live::*;
pub use pairing::{auto_pair_initiate, migrate_legacy_msg_key};
pub(crate) use state::*;
pub(crate) use targets::*;
pub(crate) use types::*;
pub(crate) use util::*;
pub use util::{PAIRING_HUMAN_ONLY, redact_secrets};
