//! Optional graphical CHAT view inside VISUAL OVERVIEW: a rich timeline of
//! the selected live chat plus a composer. Enter sends through the selected
//! mode; Alt+Enter / BYPASS sends ESC CR to skip any queue and run now.
//!
//! Layout: `mode` (chat tab selection, view switching and PLAN gate), `send`
//! (composer send plus `ChatSendPlan` and `chat_send_plan`), `snapshots` (turn
//! snapshot capture, finalize and UNDO TURN), `snapshot_panel` (turn snapshot
//! panel), `render` (CHAT mode render entry and body assembly), `status`
//! (per-render chat session fields, status/model text and auto-scroll sync),
//! `top_bar` (tab chips, session details and quick buttons), `timeline`
//! (prompt bubbles, reply cards, empty placeholder and WORKING line),
//! `composer` (queue preview, MODE switch, prompt box and ended-session row),
//! `empty` (no live chat state), and `tests`.

mod composer;
mod empty;
mod mode;
mod render;
mod send;
mod snapshot_panel;
mod snapshots;
mod status;
mod timeline;
mod top_bar;

#[cfg(test)]
mod tests;

// Same path as before the move to `send`; only used inside this module.
#[allow(unused_imports)]
pub use send::{ChatSendPlan, chat_send_plan};
