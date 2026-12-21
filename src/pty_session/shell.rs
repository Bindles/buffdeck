use std::path::{Path, PathBuf};

/// Pick the interactive shell for a CODE shell tab.
///
/// Unix: `$SHELL` when it is an absolute path that exists, else `/bin/sh`.
/// Windows: `BUFFDECK_SHELL` (absolute, exists), else `%COMSPEC%` (exists),
/// else `pwsh.exe`, else `powershell.exe` on PATH, else `cmd.exe`.
pub fn pick_shell(env_shell: Option<&str>, exists: impl Fn(&Path) -> bool) -> PathBuf {
    #[cfg(windows)]
    {
        let comspec = std::env::var("COMSPEC").ok();
        pick_windows_shell(env_shell, comspec.as_deref(), find_on_path, exists)
    }
    #[cfg(not(windows))]
    {
        if let Some(s) = env_shell.map(str::trim)
            && !s.is_empty()
            && Path::new(s).is_absolute()
            && exists(Path::new(s))
        {
            return PathBuf::from(s);
        }
        PathBuf::from("/bin/sh")
    }
}

/// Pure Windows shell choice, testable on every platform. `find_on_path`
/// resolves a bare program name (for example `pwsh.exe`) through PATH.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pick_windows_shell(
    env_shell: Option<&str>,
    comspec: Option<&str>,
    find_on_path: impl Fn(&str) -> Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let usable = |s: Option<&str>| -> Option<PathBuf> {
        let s = s?.trim();
        if s.is_empty() {
            return None;
        }
        let p = Path::new(s);
        if is_windows_abs(s) && exists(p) {
            Some(p.to_path_buf())
        } else {
            None
        }
    };
    if let Some(p) = usable(env_shell) {
        return p;
    }
    if let Some(p) = usable(comspec) {
        return p;
    }
    for name in ["pwsh.exe", "powershell.exe"] {
        if let Some(p) = find_on_path(name) {
            return p;
        }
    }
    PathBuf::from("cmd.exe")
}

/// First file called `name` in a PATH directory.
#[cfg_attr(not(windows), allow(dead_code))]
fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Arguments for a chosen interactive shell. Unix gets `-l` (login profile).
/// Windows: no arguments for `cmd.exe`; `-NoLogo` for PowerShell; never `-l`.
pub fn shell_args_for(shell: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        windows_shell_args(shell)
    }
    #[cfg(not(windows))]
    {
        let _ = shell;
        vec!["-l".to_string()]
    }
}

/// True when `s` is an absolute path on Windows (`C:\...`, `C:/...`,
/// `\\server\share`) or on this host. Keeps `pick_windows_shell` testable on
/// every platform without changing its behavior on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_windows_abs(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return true;
    }
    if s.starts_with("\\\\") || s.starts_with("//") {
        return true;
    }
    Path::new(s).is_absolute()
}

/// Lowercase basename of a shell path, treating both `/` and `\` as
/// separators so Windows paths work on Linux and in cross-platform tests.
fn win_shell_basename(shell: &Path) -> String {
    let raw = shell.to_string_lossy();
    raw.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Pure Windows shell arguments, testable on every platform.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_shell_args(shell: &Path) -> Vec<String> {
    match win_shell_basename(shell).as_str() {
        "pwsh.exe" | "pwsh" | "powershell.exe" | "powershell" => vec!["-NoLogo".to_string()],
        _ => Vec::new(),
    }
}

/// Short display name for a shell path (`pwsh.exe` -> `pwsh`, `/bin/bash` ->
/// `bash`). Used in the TERMINAL tab label so it is not Linux-only.
pub fn shell_basename(shell: &Path) -> String {
    let name = win_shell_basename(shell);
    let trimmed = name.strip_suffix(".exe").unwrap_or(&name);
    if trimmed.is_empty() {
        "shell".to_string()
    } else {
        trimmed.to_string()
    }
}

/// The user's shell for a shell tab (`$SHELL` on Unix; `BUFFDECK_SHELL`,
/// `%COMSPEC%`, PowerShell, or `cmd.exe` on Windows).
pub fn user_shell() -> PathBuf {
    #[cfg(windows)]
    {
        let env_shell = std::env::var("BUFFDECK_SHELL").ok();
        pick_shell(env_shell.as_deref(), |p| p.is_file())
    }
    #[cfg(not(windows))]
    {
        let env_shell = std::env::var("SHELL").ok();
        pick_shell(env_shell.as_deref(), |p| p.is_file())
    }
}

/// Arguments for the active shell (tests and callers that need the pair).
#[cfg(test)]
pub fn shell_args() -> Vec<String> {
    shell_args_for(&user_shell())
}
