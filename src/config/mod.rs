//! App settings, paths, profiles, CLI discovery and LAN helper values.
//!
//! Layout: `tabs` (slot, chat tab, panel and port constants, `THEMES`),
//! `layout` (`LayoutCfg` and its calm default), `settings` (`Settings` and its
//! defaults), `paths` (home and settings paths, working-folder helpers),
//! `store` (`load_settings` cache, save, account helpers), `sanitize`
//! (settings sanitizers and layout migration), `identity` (host name, machine
//! id, beacon id), `cli` (Freebuff CLI discovery and invocation), `profiles`
//! (account slots, login and held credentials), `net` (local IP and peer
//! address normalization) and `tests`.

mod cli;
mod identity;
mod layout;
mod net;
mod paths;
mod profiles;
mod sanitize;
mod settings;
mod store;
mod tabs;

#[cfg(test)]
mod tests;

// Public API (same paths as before this split): only `pub` items are
// re-exported; helpers shared between submodules stay `pub(super)`.
pub use cli::*;
pub use identity::*;
pub use layout::*;
pub use net::*;
pub use paths::*;
pub use profiles::*;
// `sanitize_autonomy_limits` keeps its old `config::sanitize_autonomy_limits`
// path; no other module calls it, so the glob re-export would look unused.
#[allow(unused_imports)]
pub use sanitize::*;
pub use settings::*;
pub use store::*;
pub use tabs::*;
