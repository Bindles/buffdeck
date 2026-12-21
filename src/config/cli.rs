//! Freebuff CLI binary discovery and `.cmd`/`.bat` invocation.

use std::path::{Path, PathBuf};

use super::paths::home_dir;

/// The standard CLI config dir (`~/.config/manicode`), which also holds the official CLI binary.
pub fn default_cli_dir() -> PathBuf {
    home_dir().join(".config").join("manicode")
}

/// Resolve the Freebuff CLI binary.
///
/// Order: `BUFFDECK_CLI_BIN`; on Windows `~/.config/manicode/freebuff.exe`,
/// then `freebuff.exe` on PATH, `%LOCALAPPDATA%/Programs/freebuff/freebuff.exe`,
/// then the npm shim `%APPDATA%/npm/freebuff.cmd`; on Unix
/// `~/.config/manicode/freebuff`.
pub fn cli_bin() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_CLI_BIN")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    #[cfg(windows)]
    {
        let default_dir = default_cli_dir();
        let local_appdata = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let appdata = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        cli_bin_in(
            &default_dir,
            local_appdata.as_deref(),
            appdata.as_deref(),
            &path_dirs,
            |p| p.is_file(),
        )
    }
    #[cfg(not(windows))]
    {
        default_cli_dir().join("freebuff")
    }
}

/// Pure Windows candidate walk (testable on every platform). The default
/// directory's `freebuff.exe` wins; a PATH `freebuff.exe` is next, then the
/// per-user install, then the npm `.cmd` shim. The default path is returned
/// when nothing exists.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn cli_bin_in(
    default_dir: &Path,
    local_appdata: Option<&Path>,
    appdata: Option<&Path>,
    path_dirs: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let exe = default_dir.join("freebuff.exe");
    if exists(&exe) {
        return exe;
    }
    for dir in path_dirs {
        let p = dir.join("freebuff.exe");
        if exists(&p) {
            return p;
        }
    }
    if let Some(local) = local_appdata {
        let p = local.join("Programs").join("freebuff").join("freebuff.exe");
        if exists(&p) {
            return p;
        }
    }
    if let Some(roaming) = appdata {
        let p = roaming.join("npm").join("freebuff.cmd");
        if exists(&p) {
            return p;
        }
    }
    exe
}

/// Program and leading arguments to start a CLI that may be a Windows batch
/// shim. `.cmd` and `.bat` files cannot start through CreateProcess directly,
/// so they run as `cmd.exe /C <shim>`. Everything else runs unchanged.
pub fn cli_invocation(bin: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    #[cfg(windows)]
    {
        let comspec = std::env::var_os("COMSPEC")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        invoke_for(bin, comspec.as_deref(), true)
    }
    #[cfg(not(windows))]
    {
        invoke_for(bin, None, false)
    }
}

/// Pure form of [`cli_invocation`], testable on every platform.
pub fn invoke_for(
    bin: &Path,
    comspec: Option<&Path>,
    windows: bool,
) -> (PathBuf, Vec<std::ffi::OsString>) {
    if windows {
        let ext = bin
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cmd" || ext == "bat" {
            let cmd = comspec
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("cmd.exe"));
            return (
                cmd,
                vec![
                    std::ffi::OsString::from("/C"),
                    bin.as_os_str().to_os_string(),
                ],
            );
        }
    }
    (bin.to_path_buf(), Vec::new())
}

pub fn cli_installed() -> bool {
    cli_bin().is_file()
}
