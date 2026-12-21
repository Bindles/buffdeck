//! App settings, paths, profiles, CLI discovery and LAN helper values.
//!
//! Layout: `tabs` (slot, chat tab, panel and port constants, `THEMES`),
//! `settings` (`LayoutCfg`, `Settings` and their defaults), `paths` (home and
//! settings paths, working-folder helpers), `store` (`load_settings` cache,
//! save, sanitizers, layout migration), `identity` (host name, machine id,
//! beacon id), `cli` (Freebuff CLI discovery and invocation), `profiles`
//! (account slots, login and held credentials), `net` (local IP and peer
//! address normalization) and `tests`.

mod cli;
mod identity;
mod net;
mod paths;
mod profiles;
mod settings;
mod store;
mod tabs;

#[cfg(test)]
mod tests;

// Public API (same paths as before this split): only `pub` items are
// re-exported; helpers shared between submodules stay `pub(super)`.
pub use cli::*;
pub use identity::*;
pub use net::*;
pub use paths::*;
pub use profiles::*;
pub use settings::*;
pub use store::*;
pub use tabs::*;
