use super::*;

/// Serializes local task-board snapshot publishing and its map file.
pub(crate) static TASK_PUBLISH_LOCK: Mutex<()> = Mutex::new(());

/// Folder that holds the `buffdeck-msg` helper command. On Windows it holds
/// `buffdeck-msg.cmd`; add this folder to PATH to use `buffdeck-msg` in
/// cmd/PowerShell outside BuffDeck terminals (BuffDeck tabs add it already).
pub(crate) fn helper_dir() -> std::path::PathBuf {
    config::buffdeck_home().join("bin")
}

/// Contents of the Windows `buffdeck-msg.cmd` wrapper. Uses labels instead of
/// parenthesized blocks so `%errorlevel%` expands at run time and the BuffDeck
/// `msg` exit code reaches the caller. Paths with spaces stay quoted and `%`
/// is doubled so cmd does not treat it as a variable.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cmd_wrapper_script(exe: &Path) -> String {
    let exe_win = exe.to_string_lossy().replace('%', "%%");
    format!(
        "@echo off\r\nrem BuffDeck agent message helper (installed by BuffDeck).\r\nif not defined BUFFDECK_BIN goto :own\r\nif not exist \"%BUFFDECK_BIN%\" goto :own\r\n\"%BUFFDECK_BIN%\" msg %*\r\nexit /b %errorlevel%\r\n:own\r\n\"{}\" msg %*\r\nexit /b %errorlevel%\r\n",
        exe_win
    )
}

fn write_executable(path: &Path, text: &str) {
    if let Ok(mut f) = fs::File::create(path) {
        let _ = f.write_all(text.as_bytes());
        let _ = f.flush();
    }
    crate::platform::make_executable(path);
}

/// Install the `buffdeck-msg` wrapper for the agent shells. It finds `buffdeck` through
/// `$BUFFDECK_BIN` or `PATH`, then falls back to this binary so uninstalled dev runs work.
pub fn install_helper() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let exe_s = exe.to_string_lossy().replace('\'', "'\\''");
    let script = format!(
        "#!/bin/sh\n# BuffDeck agent message helper (installed by BuffDeck).\n# Keep in sync with the wrapper in scripts/install.sh.\n# Finds buffdeck in this order: BUFFDECK_BIN, PATH, next to this script, then the binary that installed it.\nif [ -n \"${{BUFFDECK_BIN:-}}\" ] && [ -x \"$BUFFDECK_BIN\" ]; then\n    exec \"$BUFFDECK_BIN\" msg \"$@\"\nfi\nif command -v buffdeck >/dev/null 2>&1; then\n    exec buffdeck msg \"$@\"\nfi\nself=$(command -v \"$0\" 2>/dev/null || true)\n[ -n \"$self\" ] || self=$0\nself_dir=$(CDPATH= cd -- \"$(dirname -- \"$self\")\" 2>/dev/null && pwd) || self_dir=\nif [ -n \"$self_dir\" ] && [ -x \"$self_dir/buffdeck\" ]; then\n    exec \"$self_dir/buffdeck\" msg \"$@\"\nfi\nif [ -x '{}' ]; then\n    exec '{}' msg \"$@\"\nfi\necho \"buffdeck-msg: buffdeck not found; set BUFFDECK_BIN or put buffdeck on PATH\" >&2\nexit 127\n",
        exe_s, exe_s
    );
    let dir = helper_dir();
    let _ = fs::create_dir_all(&dir);
    write_executable(&dir.join(HELPER_NAME), &script);
    // Windows shells (cmd, PowerShell) look for .cmd/.exe, not the extensionless sh script.
    #[cfg(windows)]
    {
        write_executable(&dir.join("buffdeck-msg.cmd"), &cmd_wrapper_script(&exe));
    }
    // Also expose it in ~/.local/bin (usually on PATH) for shells outside BuffDeck tabs.
    // Skipped for test homes (BUFFDECK_HOME set) so tests never touch the user's home.
    if std::env::var_os("BUFFDECK_HOME").is_none() {
        let local_bin = config::home_dir().join(".local").join("bin");
        if local_bin.is_dir() {
            let target = local_bin.join(HELPER_NAME);
            let ours = fs::read_to_string(&target)
                .map(|t| t.contains("installed by BuffDeck"))
                .unwrap_or(true);
            if ours {
                write_executable(&target, &script);
            }
        }
    }
}

pub(crate) fn ctl_env_path() -> std::path::PathBuf {
    config::buffdeck_home().join("ctl.env")
}

/// Remove `ctl.env` so `buffdeck-msg` does not point at a closed control port.
pub fn remove_ctl_env() {
    let _ = fs::remove_file(ctl_env_path());
}

#[cfg(test)]
mod cmd_wrapper_tests {
    use super::cmd_wrapper_script;
    use std::path::Path;

    #[test]
    fn cmd_wrapper_quotes_paths_and_keeps_exit_code() {
        let s = cmd_wrapper_script(Path::new(r"C:\Program Files\Buff Deck\buffdeck.exe"));
        assert!(s.starts_with("@echo off\r\n"));
        assert!(s.contains("if not defined BUFFDECK_BIN goto :own"));
        assert!(s.contains("\"C:\\Program Files\\Buff Deck\\buffdeck.exe\" msg %*"));
        assert!(s.contains("%BUFFDECK_BIN%\" msg %*"));
        assert!(s.contains("exit /b %errorlevel%"));
        // No parenthesized blocks that would freeze errorlevel at parse time.
        assert!(!s.contains("(\r\n"));
        assert!(!s.lines().any(|l| l.trim_start().starts_with(')')));
        // Every line ends with CRLF.
        assert!(s.ends_with("\r\n"));
        assert!(!s.replace("\r\n", "").contains('\n'));
        // Percent signs in paths are doubled for cmd.
        let p = cmd_wrapper_script(Path::new(r"C:\100%Done\buffdeck.exe"));
        assert!(p.contains(r"C:\100%%Done\buffdeck.exe"));
    }
}
