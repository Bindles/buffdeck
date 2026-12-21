//! Freebuff Desktop reader: data folder resolution, cached SQLite scan, activity events and chat merge.

mod chats;
mod db;
mod home;
#[cfg(test)]
mod tests;
mod types;

pub use chats::*;
pub use db::*;
pub use home::*;
pub use types::*;
