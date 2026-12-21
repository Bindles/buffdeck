//! Optional graphical CHAT view inside VISUAL OVERVIEW: a rich timeline of
//! the selected live chat plus a composer. Enter sends through the selected
//! mode; Alt+Enter / BYPASS sends ESC CR to skip any queue and run now.
//!
//! Layout: `mode` (chat tab selection, view switching and PLAN gate), `send`
//! (composer send), `snapshots` (turn snapshot capture, finalize and UNDO
//! TURN), `snapshot_panel` (turn snapshot panel), `render` (CHAT mode render
//! entry and body assembly), `top_bar` (tab chips, session details and quick
//! buttons), `timeline` (prompt bubbles, reply cards, empty placeholder and
//! WORKING line), `composer` (queue preview, MODE switch, prompt box and
//! ended-session row), `empty` (no live chat state), and `tests`.

mod composer;
mod empty;
mod mode;
mod render;
mod send;
mod snapshot_panel;
mod snapshots;
mod timeline;
mod top_bar;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatSendPlan {
    /// Hold the prompt in BuffDeck's own per-tab queue.
    BuffDeckQueue,
    /// Type the prompt and press Enter in the CLI (CLI native queue applies).
    CliNormal,
    /// Type the prompt and send ESC CR (Alt+Enter), skipping any queue.
    CliBypass,
}

pub fn chat_send_plan(queue_enabled: bool, bypass: bool) -> ChatSendPlan {
    if bypass {
        ChatSendPlan::CliBypass
    } else if queue_enabled {
        ChatSendPlan::BuffDeckQueue
    } else {
        ChatSendPlan::CliNormal
    }
}
