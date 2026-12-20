//! Brain mode (v8): one connected CLI account coordinates the workspace.
//!
//! The brain is a reserved extra chat tab of one signed-in account. BuffDeck
//! writes it a compact prompt (`[BuffDeck brain · user]` or
//! `[BuffDeck brain · away tick #N]`) in its own folder (`<buffdeck-home>/brain`)
//! with an `AGENTS.md` playbook. The brain acts through its own CLI tools and
//! the `buffdeck-msg` helper on PATH (`list`, `ask`/`send`, `open-folder`,
//! `new-project`, `projmap`, `send-to-pc`, `brain idle|wake|status`). No new
//! LLM backend, key, daemon or network path is added: it is the same CLI login
//! the user already has, in one extra chat tab that runs only when used.

use gpui_kit::*;
use serde_json::{Value, json};
use std::path::PathBuf;

use crate::app::{AppView, Nav};
use crate::config::{
    self, EXTRA_CHAT_TABS, MAX_CHAT_TABS, MAX_PROFILES, account_tabs, is_primary_tab, tab_account,
};
use crate::log::bd_log;
use crate::theme::pal;
use crate::util::now_ms;

mod commands;
mod dispatch;
mod mode;
mod prompt;
mod state;
#[cfg(test)]
mod tests;
mod tick;

pub use prompt::*;
pub use state::*;

use prompt::{clip, collapse};
use state::{AUTO_DISPATCH_GAP_MS, same_folder};
