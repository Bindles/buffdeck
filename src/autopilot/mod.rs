//! Autopilot task store: a small persistent list of work items the brain (or a
//! human) can add, claim, and finish. It also picks which signed-in, idle
//! account should take the next task.
//!
//! Cost model: task operations are file writes. Nothing here starts a chat,
//! types a prompt, or calls an LLM.
//!
//! Layout: `types` (task records, limits, priority helpers), `store`
//! (`tasks.json` persistence, add, list, revision, remove), `dispatch`
//! (readiness, next-task pick and claim, auto-dispatch timing, account pick),
//! `lifecycle` (finish, reopen, recovery reopen, stale-lease reclaim),
//! `verify` (verify pass/fail and stored check runs), `prompt` (task prompts),
//! and `tests`.

mod dispatch;
mod lifecycle;
mod prompt;
mod store;
mod types;
mod verify;

#[cfg(test)]
mod tests;

pub use dispatch::*;
pub use lifecycle::*;
pub use prompt::*;
pub use store::*;
pub use types::*;
pub use verify::*;
