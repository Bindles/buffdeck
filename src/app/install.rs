//! Freebuff CLI install plan and installers (Windows npm package, signed tarball elsewhere).

use super::*;

/// How the Freebuff CLI gets installed on this OS. Windows uses the npm
/// package; other systems use the signed tarball.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstallPlan {
    /// Run `npm install -g freebuff` with npm found on PATH.
    WindowsNpm { npm: std::path::PathBuf },
    /// npm is missing; show the manual command and run nothing.
    WindowsNpmMissing,
    /// Signed release tarball unpacked into the CLI config dir.
    UnixTarball,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn install_plan(windows: bool, npm: Option<std::path::PathBuf>) -> InstallPlan {
    if windows {
        match npm {
            Some(npm) => InstallPlan::WindowsNpm { npm },
            None => InstallPlan::WindowsNpmMissing,
        }
    } else {
        InstallPlan::UnixTarball
    }
}

/// First `npm` launcher found on PATH (`npm.cmd` is the usual Windows shim;
/// `.exe`/`.bat` cover other installs). Pure so tests can check the walk.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn find_npm_in_path(
    dirs: &[std::path::PathBuf],
    exists: impl Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    for dir in dirs {
        for name in ["npm.cmd", "npm.exe", "npm.bat"] {
            let p = dir.join(name);
            if exists(&p) {
                return Some(p);
            }
        }
    }
    None
}

#[cfg(windows)]
pub(crate) fn find_npm_on_path() -> Option<std::path::PathBuf> {
    let dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    find_npm_in_path(&dirs, |p| p.is_file())
}

/// Windows installer: run `npm install -g freebuff` hidden with a timeout, then
/// re-resolve the CLI binary. Returns a short status line for the installer UI.
#[cfg(windows)]
pub(crate) fn do_install_cli_windows() -> String {
    const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);
    let npm = find_npm_on_path();
    match install_plan(true, npm) {
        InstallPlan::WindowsNpmMissing => {
            "err: npm was not found. Install Freebuff CLI with npm: npm install -g freebuff (Node 22+ required), then check again.".into()
        }
        InstallPlan::WindowsNpm { npm } => {
            // Run through cmd.exe so the .cmd shim starts without CreateProcess
            // errors. Put npm's own folder first on PATH so that exact npm is used.
            let mut cmd = crate::platform::hidden_command(std::ffi::OsStr::new("cmd.exe"));
            cmd.args(["/C", "npm", "install", "-g", "freebuff"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped());
            if let Some(dir) = npm.parent()
                && let Some(path) = std::env::var_os("PATH")
            {
                let mut parts = vec![dir.to_path_buf()];
                parts.extend(std::env::split_paths(&path));
                if let Ok(joined) = std::env::join_paths(parts) {
                    cmd.env("PATH", joined);
                }
            }
            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => return format!("err: could not run npm: {}", e),
            };
            let out_pipe = child.stdout.take();
            let err_pipe = child.stderr.take();
            let out_thread = std::thread::spawn(move || {
                let mut s = String::new();
                if let Some(mut p) = out_pipe {
                    use std::io::Read;
                    let _ = p.read_to_string(&mut s);
                }
                s
            });
            let err_thread = std::thread::spawn(move || {
                let mut s = String::new();
                if let Some(mut p) = err_pipe {
                    use std::io::Read;
                    let _ = p.read_to_string(&mut s);
                }
                s
            });
            let deadline = std::time::Instant::now() + TIMEOUT;
            let status = loop {
                match child.try_wait() {
                    Ok(Some(st)) => break Some(st),
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    _ => {
                        crate::platform::kill_pid(child.id());
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                }
            };
            let stdout = out_thread.join().unwrap_or_default();
            let stderr = err_thread.join().unwrap_or_default();
            let Some(status) = status else {
                return "err: npm install timed out after 180 s. Try again in a terminal: npm install -g freebuff".into();
            };
            if !status.success() {
                let detail = if stderr.trim().is_empty() {
                    &stdout
                } else {
                    &stderr
                };
                return format!(
                    "err: npm install failed: {} (install manually with: npm install -g freebuff)",
                    one_line(detail.trim(), 220)
                );
            }
            let bin = config::cli_bin();
            if bin.is_file() {
                format!("ok: Freebuff CLI installed with npm ({}).", bin.display())
            } else {
                "ok: npm install finished; Freebuff CLI was not found yet. Run it once in a terminal or restart BuffDeck.".into()
            }
        }
        InstallPlan::UnixTarball => "err: internal installer plan mismatch".into(),
    }
}

/// Download, checksum-verify and install the official Freebuff CLI into the standard config dir.
pub(crate) fn do_install_cli(dir: &std::path::Path) -> String {
    #[cfg(windows)]
    {
        let _ = dir;
        do_install_cli_windows()
    }
    #[cfg(not(windows))]
    {
        do_install_cli_unix(dir)
    }
}

/// Unix installer: signed tarball unpacked into the CLI config dir.
#[cfg(not(windows))]
pub(crate) fn do_install_cli_unix(dir: &std::path::Path) -> String {
    let cfg = dir.to_string_lossy().to_string();
    let script = format!(
        r#"set -e
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
curl -fsSL --max-time 240 -o "$TMP/cli.tgz" "https://codebuff.com/api/releases/download/0.2.39/freebuff-linux-x64.tar.gz"
SUM=$(sha256sum "$TMP/cli.tgz" | cut -d' ' -f1)
if [ "$SUM" != "838488035fc9af0fc3f032088db4334b5a1493e3476339e6c0a445d4880fa16d" ]; then echo "checksum mismatch: $SUM"; exit 2; fi
tar -xzf "$TMP/cli.tgz" -C "$TMP" || tar -xJf "$TMP/cli.tgz" -C "$TMP"
mkdir -p "{cfg}"
cp "$TMP/freebuff" "$TMP/tree-sitter.wasm" "{cfg}/"
chmod +x "{cfg}/freebuff"
echo installed
"#
    );
    match std::process::Command::new("bash")
        .arg("-c")
        .arg(&script)
        .output()
    {
        Ok(out) if out.status.success() => {
            if dir.join("freebuff").is_file() {
                "ok: Freebuff CLI v0.2.39 installed and checked.".into()
            } else {
                "err: install finished but the freebuff binary is missing.".into()
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            format!(
                "err: install failed: {}",
                one_line(if err.trim().is_empty() { &stdout } else { &err }, 220)
            )
        }
        Err(e) => format!("err: could not run installer: {}", e),
    }
}
