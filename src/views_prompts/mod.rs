//! PROMPTS screen: a History-like manager for saved queues and recovered
//! prompts. Left list = non-empty queues per tab + removed-prompt batches;
//! right pane = full prompt text with copy, edit, reorder, delete, restore.
//!
//! Layout: `types` (`PromptsUi` and small label helpers), `actions` (select,
//! open, move, delete, clear and copy handlers), `recovery_actions` (restore
//! and dismiss handlers), `render` (screen frame, search filter and
//! selection), `list` (left list pane) and `list_rows` (saved queue and
//! recovered batch rows), `detail` (right pane frame, choice and empty state),
//! `tab_detail` (one saved queue) and `tab_rows` (queued prompt rows),
//! `batch_detail` (one recovered batch) and `batch_rows` (recovered prompt
//! rows).

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{AppView, Nav};
use crate::config::{MAX_CHAT_TABS, tab_account};
use crate::prompts::{self, RecoveryBatch};
use crate::theme::{accent_for_slot, hsa, hx, hxa, pal};
use crate::util::*;
use crate::views_common::{PAGE_PAD_X, PAGE_PAD_Y, page_header};
use crate::widgets::*;

mod actions;
mod batch_detail;
mod batch_rows;
mod detail;
mod list;
mod list_rows;
mod recovery_actions;
mod render;
mod tab_detail;
mod tab_rows;
mod types;

pub use types::PromptsUi;
