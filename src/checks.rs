//! Health checks for `buffdeck --doctor`, the CHECKUP card, and COPY DIAGNOSTICS.
//!
//! One list of rows serves every caller: `(name, state, detail, fix_kind)`.

use std::fs;
use std::net::{TcpListener, UdpSocket};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config::{self, MAX_PROFILES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
    Pass,
    Fail,
    Warn,
}

impl CheckState {
    pub fn label(self) -> &'static str {
        match self {
            CheckState::Pass => "PASS",
            CheckState::Fail => "FAIL",
            CheckState::Warn => "WARN",
        }
    }
}

/// What the UI can offer to fix a failed row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FixKind {
    None,
    InstallCli,
    OpenTab(usize),
    CopyError,
    OpenConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRow {
    pub name: String,
    pub state: CheckState,
    pub detail: String,
    pub fix: FixKind,
}

impl CheckRow {
    fn new(name: impl Into<String>, state: CheckState, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            state,
            detail: detail.into(),
            fix: FixKind::None,
        }
    }

    fn with_fix(mut self, fix: FixKind) -> Self {
        self.fix = fix;
        self
    }
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let ok_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "exe" | "cmd" | "bat" | "com" | "ps1"
                )
            })
            .unwrap_or(false);
        path.is_file() && ok_ext
    }
}

/// PID of a live BuffDeck that holds `instance.lock`, if any.
fn own_instance_pid() -> Option<u32> {
    let text = fs::read_to_string(crate::instance::lock_path(&config::buffdeck_home())).ok()?;
    let pid: u32 = text
        .lines()
        .find_map(|l| l.strip_prefix("pid="))
        .and_then(|v| v.trim().parse().ok())?;
    if crate::instance::pid_running(pid) {
        Some(pid)
    } else {
        None
    }
}

/// First line of `<cli> --version`, or `None` when the binary does not answer
/// within 800 ms or prints nothing.
pub fn cli_version(bin: &Path) -> Option<String> {
    if !is_executable(bin) {
        return None;
    }
    let (program, prefix) = config::cli_invocation(bin);
    let mut child = Command::new(&program)
        .args(&prefix)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(800);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().map(|l| l.trim()).find(|l| !l.is_empty())?;
    Some(line.to_string())
}

/// Names under which the `buffdeck-msg` helper can live on PATH.
#[cfg(windows)]
const HELPER_NAMES: &[&str] = &[
    "buffdeck-msg.cmd",
    "buffdeck-msg.exe",
    "buffdeck-msg.ps1",
    "buffdeck-msg",
];
#[cfg(not(windows))]
const HELPER_NAMES: &[&str] = &["buffdeck-msg"];

fn helper_on_path() -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| {
        HELPER_NAMES
            .iter()
            .any(|name| is_executable(&dir.join(name)))
    })
}

/// Turn `cmd /C ver` output such as
/// `Microsoft Windows [Version 10.0.26100.1234]` into `Windows 11 (10.0.26100)`.
/// Works with localized text too: the version number is taken from the token
/// that looks like `major.minor.build(.revision)`.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn parse_windows_ver(text: &str) -> Option<String> {
    let mut candidate: Option<&str> = None;
    for raw in text.split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')')) {
        let tok = raw.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let parts: Vec<&str> = tok.split('.').collect();
        if parts.len() >= 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        {
            candidate = Some(tok);
            break;
        }
    }
    let tok = candidate?;
    let parts: Vec<u32> = tok
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok())
        .collect();
    if parts.len() < 3 {
        return None;
    }
    let base = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    let label = match (parts[0], parts[1]) {
        (10, 0) if parts[2] >= 22000 => "Windows 11",
        (10, 0) => "Windows 10",
        _ => return Some(format!("Windows {base}")),
    };
    Some(format!("{label} ({base})"))
}

/// Output of `cmd /C ver`, hidden with a short timeout.
#[cfg(windows)]
fn windows_ver_output() -> Option<String> {
    let mut child = crate::platform::hidden_command(std::ffi::OsStr::new("cmd.exe"))
        .args(["/C", "ver"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn os_name() -> String {
    #[cfg(windows)]
    {
        if let Some(out) = windows_ver_output()
            && let Some(name) = parse_windows_ver(&out)
        {
            return name;
        }
        format!("Windows {}", std::env::consts::ARCH)
    }
    #[cfg(not(windows))]
    {
        if let Ok(text) = fs::read_to_string("/etc/os-release") {
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                    let v = v.trim().trim_matches('"');
                    if !v.is_empty() {
                        return v.to_string();
                    }
                }
            }
        }
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

/// Run every health check. The same rows feed `--doctor`, CHECKUP, and COPY DIAGNOSTICS.
pub fn run_checks() -> Vec<CheckRow> {
    let settings = config::load_settings();
    let profiles = config::detect_profiles(&settings);
    let home = config::buffdeck_home();
    let own_pid = own_instance_pid();
    let mut rows: Vec<CheckRow> = Vec::new();

    rows.push(CheckRow::new(
        "App version",
        CheckState::Pass,
        format!("buffdeck v{}", config::VERSION),
    ));

    // CLI binary and version.
    let cli = config::cli_bin();
    if !cli.exists() {
        rows.push(
            CheckRow::new(
                "CLI binary",
                CheckState::Fail,
                format!("missing at {}", cli.display()),
            )
            .with_fix(FixKind::InstallCli),
        );
    } else if !is_executable(&cli) {
        rows.push(
            CheckRow::new(
                "CLI binary",
                CheckState::Fail,
                format!("not executable: {}", cli.display()),
            )
            .with_fix(FixKind::InstallCli),
        );
    } else {
        let ver = cli_version(&cli).unwrap_or_else(|| "version unknown".into());
        rows.push(CheckRow::new(
            "CLI binary",
            CheckState::Pass,
            format!("{} ({})", cli.display(), ver),
        ));
    }

    // tree-sitter.wasm (optional for the TUI; syntax highlighting may be limited).
    let wasm = config::default_cli_dir().join("tree-sitter.wasm");
    if wasm.is_file() {
        rows.push(CheckRow::new(
            "tree-sitter.wasm",
            CheckState::Pass,
            wasm.display().to_string(),
        ));
    } else {
        rows.push(CheckRow::new(
            "tree-sitter.wasm",
            CheckState::Warn,
            format!("not found at {} (optional)", wasm.display()),
        ));
    }

    // Login state and profile folder for each account slot.
    for slot in 0..MAX_PROFILES {
        let name = format!("Account {} login", slot + 1);
        let Some(pr) = profiles.iter().find(|p| p.slot == slot) else {
            rows.push(
                CheckRow::new(name, CheckState::Warn, "profile not detected")
                    .with_fix(FixKind::OpenTab(slot)),
            );
            continue;
        };
        let dir = pr.config_dir.display().to_string();
        if pr.logged_in {
            rows.push(CheckRow::new(
                name,
                CheckState::Pass,
                format!(
                    "{} · {} · {}",
                    pr.name,
                    pr.email.clone().unwrap_or_else(|| "no email".into()),
                    dir
                ),
            ));
        } else {
            rows.push(
                CheckRow::new(
                    name,
                    CheckState::Warn,
                    format!("not logged in · {} · {}", pr.name, dir),
                )
                .with_fix(FixKind::OpenTab(slot)),
            );
        }
    }

    // Desktop data (optional).
    let desktop = crate::desktop::scan();
    if desktop.found {
        if desktop.failed.is_empty() {
            rows.push(CheckRow::new(
                "Desktop data",
                CheckState::Pass,
                format!(
                    "{} threads, {} projects",
                    desktop.threads.len(),
                    desktop.projects.len()
                ),
            ));
        } else {
            rows.push(CheckRow::new(
                "Desktop data",
                CheckState::Warn,
                format!(
                    "{} databases could not be read: {}",
                    desktop.failed.len(),
                    desktop.failed.join(", ")
                ),
            ));
        }
    } else {
        rows.push(CheckRow::new(
            "Desktop data",
            CheckState::Warn,
            "no Freebuff Desktop data found (optional)",
        ));
    }

    // Fleet port bind test.
    let port = settings.fleet_port;
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(listener) => {
            drop(listener);
            rows.push(CheckRow::new(
                "Fleet port",
                CheckState::Pass,
                format!("port {} is free", port),
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            if let Some(pid) = own_pid {
                rows.push(CheckRow::new(
                    "Fleet port",
                    CheckState::Pass,
                    format!(
                        "port {} is in use by the running BuffDeck (pid {})",
                        port, pid
                    ),
                ));
            } else {
                rows.push(
                    CheckRow::new(
                        "Fleet port",
                        CheckState::Fail,
                        format!("port {} is in use by another program", port),
                    )
                    .with_fix(FixKind::OpenConfig),
                );
            }
        }
        Err(e) => {
            rows.push(
                CheckRow::new(
                    "Fleet port",
                    CheckState::Fail,
                    format!("port {}: {}", port, e),
                )
                .with_fix(FixKind::OpenConfig),
            );
        }
    }

    // UDP discovery port bind test.
    if !config::discovery_enabled() {
        rows.push(CheckRow::new(
            "Discovery port",
            CheckState::Pass,
            "discovery is off (BUFFDECK_NO_DISCOVERY)",
        ));
    } else {
        let dport = config::discovery_port();
        match UdpSocket::bind(("0.0.0.0", dport)) {
            Ok(sock) => {
                drop(sock);
                rows.push(CheckRow::new(
                    "Discovery port",
                    CheckState::Pass,
                    format!("UDP port {} is free", dport),
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if let Some(pid) = own_pid {
                    rows.push(CheckRow::new(
                        "Discovery port",
                        CheckState::Pass,
                        format!(
                            "UDP port {} is in use by the running BuffDeck (pid {})",
                            dport, pid
                        ),
                    ));
                } else {
                    rows.push(
                        CheckRow::new(
                            "Discovery port",
                            CheckState::Fail,
                            format!("UDP port {} is in use by another program", dport),
                        )
                        .with_fix(FixKind::OpenConfig),
                    );
                }
            }
            Err(e) => {
                rows.push(
                    CheckRow::new(
                        "Discovery port",
                        CheckState::Fail,
                        format!("UDP port {}: {}", dport, e),
                    )
                    .with_fix(FixKind::OpenConfig),
                );
            }
        }
    }

    // buffdeck-msg helper in <home>/bin and on PATH.
    let helper_dir = crate::control::helper_dir();
    #[cfg(windows)]
    let helper = helper_dir.join("buffdeck-msg.cmd");
    #[cfg(not(windows))]
    let helper = helper_dir.join("buffdeck-msg");
    let on_path = helper_on_path();
    if is_executable(&helper) {
        if on_path {
            rows.push(CheckRow::new(
                "buffdeck-msg helper",
                CheckState::Pass,
                format!("{} · on PATH", helper.display()),
            ));
        } else {
            #[cfg(windows)]
            let hint = format!(
                "add {} to PATH to use buffdeck-msg outside BuffDeck terminals",
                helper_dir.display()
            );
            #[cfg(not(windows))]
            let hint = "add it to PATH or run scripts/install.sh".to_string();
            rows.push(CheckRow::new(
                "buffdeck-msg helper",
                CheckState::Warn,
                format!("{} · not on PATH ({})", helper.display(), hint),
            ));
        }
    } else if on_path {
        rows.push(CheckRow::new(
            "buffdeck-msg helper",
            CheckState::Warn,
            format!("not in {} · found on PATH", helper.display()),
        ));
    } else {
        #[cfg(windows)]
        let detail = format!(
            "missing at {} and not on PATH (created when BuffDeck starts; add {} to PATH)",
            helper.display(),
            helper_dir.display()
        );
        #[cfg(not(windows))]
        let detail = format!("missing at {} and not on PATH", helper.display());
        rows.push(
            CheckRow::new("buffdeck-msg helper", CheckState::Fail, detail)
                .with_fix(FixKind::OpenConfig),
        );
    }

    // ctl.env state (never print the token).
    let ctl_env = home.join("ctl.env");
    match fs::read_to_string(&ctl_env) {
        Ok(text) => {
            let port = text
                .lines()
                .find_map(|l| l.strip_prefix("BUFFDECK_CTL_PORT="))
                .map(|v| v.trim().to_string());
            let has_token = text.lines().any(|l| {
                l.starts_with("BUFFDECK_CTL_TOKEN=") && l.len() > "BUFFDECK_CTL_TOKEN=".len()
            });
            match port {
                Some(p) if !p.is_empty() && has_token => rows.push(CheckRow::new(
                    "ctl.env",
                    CheckState::Pass,
                    format!("helper can reach BuffDeck on port {}", p),
                )),
                _ => rows.push(
                    CheckRow::new("ctl.env", CheckState::Fail, "ctl.env is malformed")
                        .with_fix(FixKind::CopyError),
                ),
            }
        }
        Err(_) => rows.push(CheckRow::new(
            "ctl.env",
            CheckState::Warn,
            format!(
                "not present at {} (BuffDeck is not running, or has not written it yet)",
                ctl_env.display()
            ),
        )),
    }

    // messages.json parse state.
    let messages = home.join("messages.json");
    match fs::read_to_string(&messages) {
        Err(_) => rows.push(CheckRow::new(
            "messages.json",
            CheckState::Pass,
            "no saved messages yet",
        )),
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(v) => {
                let log = v
                    .get("log")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                let pending = v
                    .get("pending")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                rows.push(CheckRow::new(
                    "messages.json",
                    CheckState::Pass,
                    format!("{} log rows, {} pending", log, pending),
                ));
            }
            Err(e) => rows.push(
                CheckRow::new(
                    "messages.json",
                    CheckState::Fail,
                    format!("cannot parse {}: {}", messages.display(), e),
                )
                .with_fix(FixKind::CopyError),
            ),
        },
    }

    // Config folder writable.
    let probe = home.join(".doctor-write-test");
    let writable = fs::create_dir_all(&home).is_ok()
        && fs::write(&probe, b"ok").is_ok()
        && fs::remove_file(&probe).is_ok();
    if writable {
        rows.push(CheckRow::new(
            "Config folder",
            CheckState::Pass,
            format!("writable: {}", home.display()),
        ));
    } else {
        rows.push(
            CheckRow::new(
                "Config folder",
                CheckState::Fail,
                format!("not writable: {}", home.display()),
            )
            .with_fix(FixKind::CopyError),
        );
    }

    rows
}

fn row_line(r: &CheckRow) -> String {
    format!("{:<4}  {}: {}", r.state.label(), r.name, r.detail)
}

/// PASS/FAIL/WARN text for `buffdeck --doctor`.
pub fn doctor_text(rows: &[CheckRow]) -> String {
    let mut out = String::new();
    for r in rows {
        out.push_str(&row_line(r));
        out.push('\n');
    }
    out
}

/// True when no row failed (warnings are allowed).
pub fn healthy(rows: &[CheckRow]) -> bool {
    !rows.iter().any(|r| r.state == CheckState::Fail)
}

/// Replace every secret value in `text` with `[redacted]`.
fn redact_with(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if !s.is_empty() {
            out = out.replace(s.as_str(), "[redacted]");
        }
    }
    out
}

/// Short text block for COPY DIAGNOSTICS: version, OS, CLI path and version,
/// doctor rows, and the last 50 log lines. Never includes `msg_key`, tokens,
/// prompts, or reply text.
pub fn diagnostics_text(rows: &[CheckRow]) -> String {
    let settings = config::load_settings();
    let cli = config::cli_bin();
    let cli_ver = if cli.is_file() {
        cli_version(&cli).unwrap_or_else(|| "version unknown".into())
    } else {
        "missing".into()
    };
    let mut out = String::new();
    out.push_str("BuffDeck diagnostics\n");
    out.push_str(&format!("version: {}\n", config::VERSION));
    out.push_str(&format!("os: {}\n", os_name()));
    out.push_str(&format!("cli: {} ({})\n", cli.display(), cli_ver));
    out.push_str(&format!("log: {}\n", crate::log::log_path().display()));
    out.push_str("\nchecks:\n");
    for r in rows {
        out.push_str(&row_line(r));
        out.push('\n');
    }
    out.push_str("\nlast 50 log lines:\n");
    for l in crate::log::tail_lines(50) {
        out.push_str(&l);
        out.push('\n');
    }
    let mut secrets: Vec<String> = Vec::new();
    if !settings.msg_key.is_empty() {
        secrets.push(settings.msg_key.clone());
    }
    if let Ok(tok) = std::env::var("BUFFDECK_CTL_TOKEN")
        && !tok.is_empty()
    {
        secrets.push(tok);
    }
    redact_with(&out, &secrets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_text_and_healthy() {
        let rows = vec![
            CheckRow::new("A", CheckState::Pass, "fine"),
            CheckRow::new("B", CheckState::Warn, "optional"),
        ];
        assert!(healthy(&rows));
        let text = doctor_text(&rows);
        assert!(text.contains("PASS  A: fine"));
        assert!(text.contains("WARN  B: optional"));
        let bad = vec![CheckRow::new(
            "CLI binary",
            CheckState::Fail,
            "missing at /nonexistent",
        )];
        assert!(!healthy(&bad));
        assert!(doctor_text(&bad).contains("FAIL  CLI binary: missing at /nonexistent"));
    }

    #[test]
    fn diagnostics_text_redacts_secrets() {
        let _env_guard = crate::util::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let home = std::env::temp_dir().join(format!("bd_checks_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        fs::write(
            home.join("settings.json"),
            r#"{"msg_key":"SUPERSECRETKEY42","machine_name":"test-pc"}"#,
        )
        .unwrap();
        let old_home = std::env::var_os("BUFFDECK_HOME");
        let old_tok = std::env::var_os("BUFFDECK_CTL_TOKEN");
        unsafe {
            std::env::set_var("BUFFDECK_HOME", &home);
            std::env::set_var("BUFFDECK_CTL_TOKEN", "CTLTOKEN999");
        }
        let rows = vec![CheckRow::new(
            "App version",
            CheckState::Pass,
            "buffdeck v0.2.0",
        )];
        let text = diagnostics_text(&rows);
        assert!(text.contains("checks:"));
        assert!(text.contains("PASS  App version: buffdeck v0.2.0"));
        assert!(
            !text.contains("SUPERSECRETKEY42"),
            "msg_key leaked: {}",
            text
        );
        assert!(!text.contains("CTLTOKEN999"), "ctl token leaked: {}", text);
        unsafe {
            match old_home {
                Some(v) => std::env::set_var("BUFFDECK_HOME", v),
                None => std::env::remove_var("BUFFDECK_HOME"),
            }
            match old_tok {
                Some(v) => std::env::set_var("BUFFDECK_CTL_TOKEN", v),
                None => std::env::remove_var("BUFFDECK_CTL_TOKEN"),
            }
        }
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn redact_replaces_every_secret() {
        let out = redact_with("key=abc and tok=xyz", &["abc".into(), "xyz".into()]);
        assert_eq!(out, "key=[redacted] and tok=[redacted]");
    }

    #[test]
    fn windows_ver_is_parsed_into_friendly_name() {
        assert_eq!(
            parse_windows_ver("Microsoft Windows [Version 10.0.26100.1234]").as_deref(),
            Some("Windows 11 (10.0.26100)")
        );
        assert_eq!(
            parse_windows_ver("Microsoft Windows [Version 10.0.19045.3803]").as_deref(),
            Some("Windows 10 (10.0.19045)")
        );
        assert_eq!(
            parse_windows_ver("Microsoft Windows [Versión 10.0.22631.4317]").as_deref(),
            Some("Windows 11 (10.0.22631)")
        );
        assert_eq!(
            parse_windows_ver("Microsoft Windows [Version 6.3.9600]").as_deref(),
            Some("Windows 6.3.9600")
        );
        assert_eq!(parse_windows_ver("no version here"), None);
        assert_eq!(parse_windows_ver(""), None);
    }
}
