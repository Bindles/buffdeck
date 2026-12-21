//! Local-only CODE preview (DP6).
//!
//! There is no webview in this app. The PREVIEW tab reads a local HTML/text
//! file inside the project folder or fetches one loopback HTTP URL
//! (`127.0.0.1`, `localhost`, or `[::1]`) with a short timeout and a byte cap.
//! HTML is rendered to readable lines; scripts, styles, and remote redirects
//! are stripped/refused. Nothing here contacts a non-loopback address.
//! A separate browser handoff validates a loopback HTTP or HTTPS URL and
//! opens it in the system default browser for real rendering (no webview).

use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

mod candidates;
mod html;
mod http;
mod load;
mod local;
mod types;
mod url;

#[cfg(test)]
mod tests;

// Public API (same paths as before the split). Only `pub` items are
// re-exported; split helpers stay inside `preview` as `pub(super)`.
pub use candidates::*;
pub use html::*;
pub use load::*;
pub use types::*;
pub use url::*;

// Helpers shared between the submodules through `use super::*`; rustc does not
// count names reached only through a child glob import, so allow the lint.
#[allow(unused_imports)]
use candidates::*;
#[allow(unused_imports)]
use html::*;
#[allow(unused_imports)]
use http::*;
#[allow(unused_imports)]
use load::*;
#[allow(unused_imports)]
use local::*;
#[allow(unused_imports)]
use types::*;
#[allow(unused_imports)]
use url::*;
