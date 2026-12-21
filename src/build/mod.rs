//! Build loop: turn one goal into an autonomous software build.
//!
//! A build is a persistent record plus a small graph of autopilot tasks:
//! 1. `plan`: an agent reads the goal and adds concrete build tasks with
//!    dependencies and an optional verify command.
//! 2. `build`: BuffDeck dispatches ready tasks (unmet dependencies are skipped).
//!    When a worker closes a task, BuffDeck runs its `verify` command in the
//!    task folder. A failed check goes back to the worker with the output.
//! 3. `review`: when every task is closed, a reviewer agent inspects the result
//!    and either closes the build or adds follow-up tasks (up to `max_rounds`).
//!
//! Cost model: task/build reads and writes are files; verify commands run only
//! when a task names one, inside that task's folder, with a timeout and redacted
//! output. Nothing here calls an LLM or starts a chat.
//!
//! Layout: `types` (records and limits), `store` (builds.json persistence,
//! listing, creation and status), `tick` (state machine and recovery),
//! `report` (Markdown reports, saved-report history and cache), `verify`
//! (verify command guard and runner), and `tests`.

mod report;
mod store;
mod tick;
mod types;
mod verify;

#[cfg(test)]
mod tests;

pub use report::*;
pub use store::*;
pub use tick::*;
pub use types::*;
pub use verify::*;

// Helpers shared between the submodules through `use super::*`; rustc does not
// count names reached only through a child glob import, so allow the lint.
#[allow(unused_imports)]
use report::*;
#[allow(unused_imports)]
use store::*;
#[allow(unused_imports)]
use types::*;
