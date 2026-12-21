//! Pseudo-terminal sessions for Freebuff CLI, provider, and shell tabs: PTY
//! spawn, screen snapshots and scrollback, key encoding, shell choice, and
//! incognito tab marks.
//!
//! Layout: `screen` (cell runs, screen snapshots, scrollback rows, color
//! mapping), `shell` (Unix and Windows shell pick and arguments), `keys`
//! (`encode_key`), `incognito` (`IncognitoTabs`), `session` (`PtySession`
//! spawn and methods), `portable_tests` (shell and key tests on every
//! platform), `win_probe` (ignored live Windows probes), and `tests` (Unix
//! `/bin/sh` session tests).

mod incognito;
mod keys;
mod screen;
mod session;
mod shell;

#[cfg(test)]
mod portable_tests;
#[cfg(all(test, unix))]
mod tests;
#[cfg(all(test, windows))]
mod win_probe;

pub use incognito::*;
pub use keys::*;
pub use screen::*;
pub use session::*;
pub use shell::*;

// Helpers shared between the submodules through `use super::*`; rustc does not
// count names reached only through a child glob import, so allow the lint.
#[allow(unused_imports)]
use incognito::*;
#[allow(unused_imports)]
use keys::*;
#[allow(unused_imports)]
use screen::*;
#[allow(unused_imports)]
use session::*;
#[allow(unused_imports)]
use shell::*;
