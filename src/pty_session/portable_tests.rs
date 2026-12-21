// Cross-platform tests: pure shell choice, basename, and key encoding. These
// run on Windows too (the PTY spawn tests below need `/bin/sh`).
use std::path::{Path, PathBuf};

use super::*;

fn pb(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn windows_shell_prefers_override_then_comspec_then_pwsh_then_powershell_then_cmd() {
    let exists = |p: &Path| {
        p == Path::new(r"C:\Tools\bash.exe") || p == Path::new(r"C:\Windows\System32\cmd.exe")
    };
    let no_path = |_: &str| None;
    // BUFFDECK_SHELL wins when absolute and present.
    assert_eq!(
        pick_windows_shell(
            Some(r"C:\Tools\bash.exe"),
            Some(r"C:\Windows\System32\cmd.exe"),
            no_path,
            exists
        ),
        pb(r"C:\Tools\bash.exe")
    );
    // Relative or missing override is ignored; COMSPEC is next.
    assert_eq!(
        pick_windows_shell(
            Some("bash.exe"),
            Some(r"C:\Windows\System32\cmd.exe"),
            no_path,
            exists
        ),
        pb(r"C:\Windows\System32\cmd.exe")
    );
    assert_eq!(
        pick_windows_shell(
            Some(r"C:\no\such.exe"),
            Some(r"C:\Windows\System32\cmd.exe"),
            no_path,
            exists
        ),
        pb(r"C:\Windows\System32\cmd.exe")
    );
    // No usable COMSPEC: pwsh.exe on PATH wins over powershell.exe.
    let find_both = |name: &str| match name {
        "pwsh.exe" => Some(pb(r"C:\Program Files\PowerShell\7\pwsh.exe")),
        "powershell.exe" => Some(pb(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        )),
        _ => None,
    };
    assert_eq!(
        pick_windows_shell(None, None, find_both, |_| false),
        pb(r"C:\Program Files\PowerShell\7\pwsh.exe")
    );
    let only_ps = |name: &str| match name {
        "powershell.exe" => Some(pb(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        )),
        _ => None,
    };
    assert_eq!(
        pick_windows_shell(None, None, only_ps, |_| false),
        pb(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
    );
    // Nothing found: plain cmd.exe.
    assert_eq!(
        pick_windows_shell(None, None, no_path, |_| false),
        pb("cmd.exe")
    );
    // A COMSPEC that does not exist falls through to PATH lookup.
    assert_eq!(
        pick_windows_shell(None, Some(r"C:\missing\cmd.exe"), find_both, |_| false),
        pb(r"C:\Program Files\PowerShell\7\pwsh.exe")
    );
}

#[test]
fn windows_shell_args_never_use_login_flag() {
    assert!(windows_shell_args(Path::new(r"C:\Windows\System32\cmd.exe")).is_empty());
    assert!(windows_shell_args(Path::new("cmd.exe")).is_empty());
    assert_eq!(
        windows_shell_args(Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe")),
        vec!["-NoLogo".to_string()]
    );
    assert_eq!(
        windows_shell_args(Path::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"
        )),
        vec!["-NoLogo".to_string()]
    );
    assert!(windows_shell_args(Path::new(r"C:\Program Files\Git\bin\bash.exe")).is_empty());
}

#[test]
fn shell_basename_strips_dirs_and_exe() {
    assert_eq!(
        shell_basename(Path::new(r"C:\Program Files\PowerShell\7\pwsh.exe")),
        "pwsh"
    );
    assert_eq!(shell_basename(Path::new("/bin/bash")), "bash");
    assert_eq!(shell_basename(Path::new("cmd.exe")), "cmd");
    assert_eq!(shell_basename(Path::new("")), "shell");
}

#[test]
fn encode_key_maps_control_navigation_modifiers_and_text() {
    let key = |k: &str, ch: Option<&str>, ctrl: bool, alt: bool, shift: bool, app: bool| {
        encode_key(k, ch, ctrl, alt, shift, app)
    };
    // Enter, Escape, Tab, Backspace, Ctrl+C (same bytes a ConPTY shell expects).
    assert_eq!(
        key("enter", None, false, false, false, false),
        Some(b"\r".to_vec())
    );
    assert_eq!(
        key("escape", None, false, false, false, false),
        Some(b"\x1b".to_vec())
    );
    assert_eq!(
        key("tab", None, false, false, false, false),
        Some(b"\t".to_vec())
    );
    assert_eq!(
        key("tab", None, false, false, true, false),
        Some(b"\x1b[Z".to_vec())
    );
    assert_eq!(
        key("backspace", None, false, false, false, false),
        Some(vec![0x7f])
    );
    assert_eq!(
        key("backspace", None, true, false, false, false),
        Some(vec![0x08])
    );
    assert_eq!(
        key("c", Some("C"), true, false, false, false),
        Some(vec![0x03])
    );
    // Arrows: CSI, application-cursor SS3, and modified CSI.
    assert_eq!(
        key("up", None, false, false, false, false),
        Some(b"\x1b[A".to_vec())
    );
    assert_eq!(
        key("up", None, false, false, false, true),
        Some(b"\x1bOA".to_vec())
    );
    assert_eq!(
        key("right", None, false, false, true, false),
        Some(b"\x1b[1;2C".to_vec())
    );
    assert_eq!(
        key("left", None, false, false, false, false),
        Some(b"\x1b[D".to_vec())
    );
    assert_eq!(
        key("down", None, false, false, false, false),
        Some(b"\x1b[B".to_vec())
    );
    assert_eq!(
        key("home", None, false, false, false, false),
        Some(b"\x1b[H".to_vec())
    );
    assert_eq!(
        key("end", None, false, false, false, false),
        Some(b"\x1b[F".to_vec())
    );
    // Tilde sequences.
    assert_eq!(
        key("pageup", None, false, false, false, false),
        Some(b"\x1b[5~".to_vec())
    );
    assert_eq!(
        key("delete", None, true, false, false, false),
        Some(b"\x1b[3;5~".to_vec())
    );
    assert_eq!(
        key("f1", None, false, false, false, false),
        Some(b"\x1bOP".to_vec())
    );
    // Alt prefixes ESC; UTF-8 text passes through unchanged.
    assert_eq!(
        key("x", Some("x"), false, true, false, false),
        Some(vec![0x1b, b'x'])
    );
    assert_eq!(
        key("e", Some("é"), false, false, false, false),
        Some("é".as_bytes().to_vec())
    );
    assert_eq!(
        key("space", None, false, false, false, false),
        Some(b" ".to_vec())
    );
    assert_eq!(key("", None, false, false, false, false), None);
}

#[cfg(windows)]
#[test]
fn windows_active_shell_args_are_not_login_flags() {
    let shell = user_shell();
    let args = shell_args();
    assert!(!shell.as_os_str().is_empty());
    assert!(
        !args.iter().any(|a| a == "-l" || a == "--login"),
        "Windows shell must not get a Unix login flag: {args:?}"
    );
    assert_eq!(args, windows_shell_args(&shell));
    assert!(!shell_basename(&shell).is_empty());
}
