//! DECK account terminal column: the live terminal render, the sign-in
//! bar, terminal scrollback/search/drag selection, and the terminal UI state
//! structs shared with `AppView`.

mod keys;
mod login;
mod render;
mod select;
mod view;

pub use view::*;
