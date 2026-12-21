//! Preview page and URL types plus the module limits.

use super::*;

/// Maximum HTTP body bytes kept for one preview.
pub const PREVIEW_MAX_BYTES: usize = 256 * 1024;
/// Maximum local HTML/text file bytes shown in one preview.
pub const PREVIEW_FILE_MAX_BYTES: usize = 512 * 1024;
/// Loopback HTTP connect and read timeout.
pub const PREVIEW_TIMEOUT_MS: u64 = 1500;
/// Maximum rendered lines in the readable view.
pub const PREVIEW_MAX_LINES: usize = 600;
/// Maximum characters kept from one rendered line.
pub const PREVIEW_MAX_LINE_CHARS: usize = 400;
/// Maximum redirects followed (loopback only).
pub(super) const PREVIEW_MAX_REDIRECTS: u8 = 3;
/// Maximum HTTP response header bytes.
pub(super) const PREVIEW_MAX_HEADER_BYTES: usize = 32 * 1024;
/// Maximum `package.json` bytes read for candidate detection.
pub(super) const PACKAGE_JSON_MAX_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreviewKind {
    #[default]
    None,
    LocalFile,
    LoopbackHttp,
}

impl PreviewKind {
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    pub fn as_str(self) -> &'static str {
        match self {
            PreviewKind::None => "none",
            PreviewKind::LocalFile => "local-file",
            PreviewKind::LoopbackHttp => "loopback-http",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewLineKind {
    Text,
    Heading,
    Link,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewLine {
    pub kind: PreviewLineKind,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewPage {
    pub target: String,
    pub kind: PreviewKind,
    pub status: Option<u16>,
    pub title: String,
    pub bytes: usize,
    pub lines: Vec<PreviewLine>,
    pub truncated: bool,
    pub error: String,
}

impl PreviewPage {
    pub fn ok(&self) -> bool {
        self.error.is_empty()
    }
}

/// One selectable preview source discovered from the open project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub label: String,
    pub target: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopbackUrl {
    pub host: String,
    pub port: u16,
    /// Request path plus optional query, no fragment.
    pub path: String,
    /// Host header value (host:port).
    pub host_header: String,
}

impl LoopbackUrl {
    pub fn display(&self) -> String {
        format!("http://{}{}", self.host_header, self.path)
    }

    pub(super) fn connect_addr(&self) -> SocketAddr {
        if self.host == "[::1]" {
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), self.port)
        } else {
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port)
        }
    }
}

/// A validated loopback URL handed to the system default browser. It keeps
/// the scheme (`http` or `https`) and the normalized `host:port`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserUrl {
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub host_header: String,
}

impl BrowserUrl {
    pub fn display(&self) -> String {
        format!("{}://{}{}", self.scheme, self.host_header, self.path)
    }
}
