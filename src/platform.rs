//! Small OS helpers so BuffDeck builds and runs on Linux and Windows.

use std::fs;
use std::path::Path;

/// Mark a file as executable (0755 on Unix). No-op on Windows.
pub fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Restrict a file to its owner (0600 on Unix). No-op on Windows.
pub fn set_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Create a private file (0600 on Unix) for writing, truncated.
pub fn create_private(path: &Path) -> std::io::Result<fs::File> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Ask a process to stop (SIGTERM on Unix). No-op on Windows.
pub fn terminate_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
    }
}

/// Strip the Windows extended-length prefix (`\\?\`) that `fs::canonicalize` adds.
/// Node CLIs and `cmd.exe` do not accept `\\?\C:\...` as a working directory.
pub fn strip_win_prefix_str(text: &str) -> String {
    #[cfg(windows)]
    {
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{}", rest);
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return rest.to_string();
        }
    }
    text.to_string()
}

/// [`strip_win_prefix_str`] for a path.
pub fn strip_win_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    std::path::PathBuf::from(strip_win_prefix_str(&path.to_string_lossy()))
}

/// Force-kill a process (SIGKILL on Unix, `taskkill /F /T` on Windows).
pub fn kill_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string(), "/T"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
