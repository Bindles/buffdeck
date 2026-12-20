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

pub(crate) use answer::*;
pub(crate) use chat::*;
pub(crate) use parse::*;
pub(crate) use process::*;
pub(crate) use scan::*;
pub(crate) use types::*;
