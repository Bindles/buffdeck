//! Pure WORKBENCH grouping model: grouped project sidebar, provider rows, and
//! the Chat/Code switch. No UI; the only file read is `<project>/.git/HEAD` for
//! the sidebar project details. Easy to test and to reuse in Astra 6.3.

mod groups;
mod hover;
mod projects;
#[cfg(test)]
mod tests;

pub use groups::*;
pub use hover::*;
pub use projects::*;
