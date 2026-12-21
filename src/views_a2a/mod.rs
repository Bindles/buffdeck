//! AGENTS: native viewer and composer for the agent2agent (`a2a`) mailbox.
//!
//! Reads the shared git mailbox files directly (fast, offline) and sends
//! messages, replies, and receipts through the `a2a` CLI. The layout matches
//! the rest of BuffDeck: calm cards, one accent, dense but readable lists.
//!
//! Layout: `types` (`A2aMode`, `A2aUi`), `style` (kind/priority colors and
//! short dates), `rows` (thread list row), `render` (page shell), `select`
//! (visible-thread filter and selection for the render pass), `header` (page
//! header, KPI row, TASK LOOP and AGENTS strips, mailbox-not-found page),
//! `compose` (compose card), `list` (mode chips and the thread/notes list),
//! `detail` (note detail and empty right pane), `thread` (thread detail and
//! reply box), `thread_rows` (message cards with receipts), and `actions`
//! (tick, refresh, send, reply, receipts, sync, task import, mark read).

mod actions;
mod compose;
mod detail;
mod header;
mod list;
mod render;
mod rows;
mod select;
mod style;
mod thread;
mod thread_rows;
mod types;

pub use types::*;
