//! Code workspace core: project file tree, read-only preview, git status and
//! diff, command runner, and parallel git worktrees.
//!
//! Pure helpers plus local git/process calls. Nothing here logs command text or
//! output, and nothing changes git history (no commit, push, reset, or force
//! worktree removal).
//!
//! Layout: `types` (limits and data types), `util` (path and UTF-8 helpers),
//! `tree` (project tree scan), `search` (project-wide text search), `files`
//! (read-only preview and safe edit/create), `git` (status and diff), `run`
//! (command runner and capped capture), `worktree` (parallel worktrees), and
//! `tests`.

mod files;
mod git;
mod run;
mod search;
mod tree;
mod types;
mod util;
mod worktree;

#[cfg(test)]
mod tests;

pub use files::*;
pub use git::*;

/// Read the committed revision for evidence inspection without staging any files.
pub(crate) fn review_revision(root: &std::path::Path) -> Option<String> {
    git::git_out(root, &["rev-parse", "--verify", "HEAD"])
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|s| !s.is_empty())
}
pub use run::*;
pub use search::*;
pub use tree::*;
pub use types::*;
pub use worktree::*;
