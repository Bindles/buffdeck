//! Small OS helpers so BuffDeck builds and runs on Linux and Windows.

use std::fs;
use std::path::Path;

/// Display a project received from either OS without exposing its parent path.
/// This is for labels only. Filesystem operations still use native paths.
pub fn project_label(path: &str) -> Option<&str> {
    let leaf = path
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()?
        .trim();
    (!matches!(leaf, "" | "." | "..") && !leaf.ends_with(':')).then_some(leaf)
}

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

/// Windows process-creation flag: start a console program with no visible window.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Arguments for the graceful Windows stop command (`taskkill /PID <pid>`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_taskkill_args(pid: u32) -> Vec<String> {
    vec!["/PID".to_string(), pid.to_string()]
}

/// Ask a process to stop (SIGTERM on Unix, `taskkill /PID` without `/F` on Windows).
pub fn terminate_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        // `taskkill` without `/F` asks windows to close; callers that need a
        // guaranteed stop follow up with `kill_pid` (`taskkill /F /T`).
        let _ = hidden_command(std::ffi::OsStr::new("taskkill"))
            .args(win_taskkill_args(pid))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
    }
}

/// A `Command` that starts without a console window on Windows. No-op on Unix.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hidden_command(program: &std::ffi::OsStr) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Clear the inheritance flag on this process's own standard handles.
///
/// A background child spawned afterwards with NUL or file stdio then cannot
/// inherit a caller's stdout capture pipe, so the caller reads the result and
/// hits end-of-file as soon as this process exits. Without this, a piped
/// `ctl agents start` waits until the hidden side agent itself ends. No-op on
/// Unix, where only the stdio handles passed to a child are inherited.
pub fn detach_std_handles() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            GetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
        };
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let handle = unsafe { GetStdHandle(which) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                continue;
            }
            let mut flags = 0u32;
            if unsafe { GetHandleInformation(handle, &mut flags) } != 0
                && flags & HANDLE_FLAG_INHERIT != 0
            {
                unsafe {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
}

/// Pick a PowerShell executable on Windows: Windows PowerShell 5.1 in
/// `%SystemRoot%` first (it always has WinForms and CIM), then `pwsh.exe` and
/// `powershell.exe` from `PATH`, then the bare `powershell.exe` name.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pick_powershell(
    system_root: Option<&Path>,
    path_dirs: &[std::path::PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> std::path::PathBuf {
    if let Some(root) = system_root {
        let p = root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if exists(&p) {
            return p;
        }
    }
    for name in ["pwsh.exe", "powershell.exe"] {
        for dir in path_dirs {
            let p = dir.join(name);
            if exists(&p) {
                return p;
            }
        }
    }
    std::path::PathBuf::from("powershell.exe")
}

/// PowerShell for hidden background helpers on Windows, or `None` when no
/// PowerShell can be found. `BUFFDECK_POWERSHELL` overrides the choice.
#[cfg(windows)]
pub fn powershell_program() -> Option<std::path::PathBuf> {
    if let Some(v) = std::env::var_os("BUFFDECK_POWERSHELL")
        && !v.is_empty()
    {
        return Some(std::path::PathBuf::from(v));
    }
    let path_dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let system_root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from);
    let found = pick_powershell(system_root.as_deref(), &path_dirs, |p| p.is_file());
    // A bare `powershell.exe` means nothing was found; let the caller try it
    // anyway only when PATH lookup can still succeed.
    if found.is_absolute()
        || found.components().count() > 1
        || path_dirs.iter().any(|d| d.join("powershell.exe").is_file())
    {
        Some(found)
    } else {
        None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_taskkill_args_are_graceful_pid_only() {
        assert_eq!(win_taskkill_args(4242), vec!["/PID", "4242"]);
        assert!(win_taskkill_args(7).iter().all(|a| a != "/F"));
    }

    #[test]
    fn pick_powershell_prefers_windows_powershell_then_pwsh() {
        let root = Path::new(r"C:\Windows");
        let dirs = vec![
            std::path::PathBuf::from(r"C:\Program Files\PowerShell\7"),
            std::path::PathBuf::from(r"D:\Tools\ps"),
        ];
        let sys = root.join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let pwsh = dirs[0].join("pwsh.exe");
        let ps_path = dirs[1].join("powershell.exe");
        let all = |p: &Path| p == sys.as_path() || p == pwsh.as_path() || p == ps_path.as_path();
        assert_eq!(pick_powershell(Some(root), &dirs, all), sys);
        let no_sys = |p: &Path| p == pwsh.as_path() || p == ps_path.as_path();
        assert_eq!(pick_powershell(Some(root), &dirs, no_sys), pwsh);
        let only_ps = |p: &Path| p == ps_path.as_path();
        assert_eq!(pick_powershell(Some(root), &dirs, only_ps), ps_path);
        let none = |_: &Path| false;
        assert_eq!(
            pick_powershell(Some(root), &dirs, none),
            std::path::PathBuf::from("powershell.exe")
        );
    }

    #[cfg(windows)]
    #[test]
    fn hidden_command_runs_without_a_console_window() {
        let status = hidden_command(std::ffi::OsStr::new("cmd.exe"))
            .args(["/C", "exit 0"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
    }

    #[cfg(windows)]
    #[test]
    fn detach_std_handles_clears_inherit_on_std_handles() {
        // Run the check in its own test process so the shared test harness
        // keeps its own standard handles.
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe)
            .args([
                "--exact",
                "platform::tests::detach_std_handles_helper",
                "--ignored",
                "--nocapture",
            ])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{} {}",
            text,
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(text.contains("inherit cleared"), "{}", text);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "helper run in its own process by detach_std_handles_clears_inherit_on_std_handles"]
    fn detach_std_handles_helper() {
        use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE_FLAG_INHERIT};
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        };
        detach_std_handles();
        let mut seen = 0;
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let handle = unsafe { GetStdHandle(which) };
            if handle.is_null() {
                continue;
            }
            let mut flags = 0u32;
            if unsafe { GetHandleInformation(handle, &mut flags) } != 0 {
                assert_eq!(
                    flags & HANDLE_FLAG_INHERIT,
                    0,
                    "standard handle {which} is still inheritable"
                );
                seen += 1;
            }
        }
        assert!(seen >= 1, "no standard handle to check");
        println!("inherit cleared");
    }
}
