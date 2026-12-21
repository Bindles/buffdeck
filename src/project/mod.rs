//! Create new projects that match ProjMap's layout and map file.
//!
//! ProjMap (`~/Projects/projmap`, `src/projects.rs`) owns project metadata:
//! a folder with `README.md`, `AGENTS.md`, `TODO.md`, a git repo, and an entry
//! in `<root>/.projmap.json`. This module mirrors those rules and stubs so a
//! project made from BuffDeck shows up in ProjMap with all checks green, and
//! adds `<folder>/.freebuff/project-id` (the stable project id ProjMap and
//! BuffDeck read) plus a small `.freebuff/.gitignore`.
//!
//! BuffDeck never edits existing ProjMap files. The map is read, one entry is
//! added, and the result is written atomically with the same `.bak` copy.
//!
//! Also here: project preflight checks (overlap with existing projects and
//! machine fit), simple folder-only project creation, opening the ProjMap app,
//! and one-click sending a file or folder to another PC through Lan Mouse's
//! shared clipboard (wl-copy text/uri-list).
//!
//! Layout: `create` (folder stubs, `.projmap.json` map, simple and goal
//! projects, rollback), `preflight` (overlap and machine checks), `projmap`
//! (binary discovery, running PIDs, focus and launch), `lan` (send to PC via
//! Lan Mouse + wl-copy) and `tests`.

mod create;
mod lan;
mod preflight;
mod projmap;

#[cfg(test)]
mod tests;

// Public API (same paths as before the split): only `pub` items are
// re-exported; helpers shared between submodules stay `pub(super)`.
pub use create::*;
pub use lan::*;
pub use preflight::*;
pub use projmap::*;

// Helpers shared between the submodules through `use super::*`; rustc does not
// count names reached only through a child glob import, so allow the lint.
#[allow(unused_imports)]
use create::*;
#[allow(unused_imports)]
use lan::*;
#[allow(unused_imports)]
use preflight::*;
#[allow(unused_imports)]
use projmap::*;
