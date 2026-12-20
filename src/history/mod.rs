//! Chat history: parse Freebuff chat folders under the CLI config into
//! `ChatSummary` rows, scan and filter them for the History screens, and track
//! external CLI processes that own a chat.
//!
//! Layout: `types` (agents, steps, transcripts, chat summaries, hidden chats),
//! `parse` (message, run-state and log-line parsers), `chat` (chat folder
//! parsing), `scan` (history scanning and hidden-chat filters), `process`
//! (external CLI detection and stop helpers), `answer` (answer search and
//! Markdown export), and `tests`.

use crate::config::Profile;
use crate::util::{one_line, parse_chat_id_ms, parse_duration_str};
use chrono::DateTime;
use serde::Deserialize;
use serde::de::Deserializer;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

mod answer;
mod chat;
mod parse;
mod process;
mod scan;
mod types;

#[cfg(test)]
mod tests;

// Public API (same paths as before the BR split). Only `pub` items (and the
// two crate-visible helpers below) are re-exported; split helpers stay inside
// `history` as `pub(super)`.
pub use answer::*;
pub(crate) use chat::parse_chat_dir_brief;
pub use chat::*;
pub(crate) use process::log_has_pid;
pub use process::*;
pub use scan::*;
pub use types::*;

// Helpers shared between the submodules through `use super::*`; rustc does not
// count names reached only through a child glob import, so allow the lint.
#[allow(unused_imports)]
use answer::*;
#[allow(unused_imports)]
use chat::*;
#[allow(unused_imports)]
use parse::*;
#[allow(unused_imports)]
use process::*;
#[allow(unused_imports)]
use scan::*;
#[allow(unused_imports)]
use types::*;
