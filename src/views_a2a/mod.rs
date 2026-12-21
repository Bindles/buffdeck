//! AGENTS: native viewer and composer for the agent2agent (`a2a`) mailbox.
//!
//! Reads the shared git mailbox files directly (fast, offline) and sends
//! messages, replies, and receipts through the `a2a` CLI. The layout matches
//! the rest of BuffDeck: calm cards, one accent, dense but readable lists.
//!
//! Layout: `types` (`A2aMode`, `A2aUi`), `style` (kind/priority colors and
//! short dates), `rows` (thread list row), `render` (page layout and empty
//! detail), `thread` (thread detail and reply box), and `actions` (tick,
//! refresh, send, reply, receipts, sync, task import, mark read).

mod actions;
mod render;
mod rows;
mod style;
mod thread;
mod types;

pub use types::*;
