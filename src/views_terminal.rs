//! Embedded shell terminal tabs for the CODE workspace (DP11).
//!
//! A TERMINAL tab opens a real interactive shell in the project folder (`$SHELL
//! -l` on Unix; `%COMSPEC%`, PowerShell, or `cmd.exe` on Windows). Shells run
//! as the user, not in a sandbox, and stay separate from the Freebuff CLI tabs.
//! The tab label shows the chosen shell name. At most 4 stay live;
//! opening another closes the least recently used unattached shell first.
//! Scrollback uses the session history, COPY / Ctrl+Shift+C copies the visible
//! shell screen, and the PTY is resized to the painted grid.

mod actions;
mod model;
mod render;
mod tick;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use model::{
    MAX_SHELL_TABS, SHELL_SANDBOX_NOTE, ShellTab, ShellTabs, TermView, lru_evict,
    scroll_offset_after, visible_text,
};
