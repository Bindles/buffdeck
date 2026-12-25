//! Per-PC launch tools: read tool lists from `pcs.json` and start them once
//! at BuffDeck launch. Pure pieces are offline-testable.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One box in `<buffdeck_home>/pcs.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PcConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub mac: String,
    #[serde(default)]
    pub os: String,
    /// Tools to start when BuffDeck launches on this PC. Each line is a path
    /// or a command line with optional arguments.
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCommand {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolLaunch {
    pub line: String,
    pub resolved: Option<PathBuf>,
    pub started: bool,
    pub error: Option<String>,
}

pub fn pcs_path() -> PathBuf {
    crate::config::buffdeck_home().join("pcs.json")
}

/// Read `pcs.json`. Missing or bad JSON gives an empty list. Entries with no
/// name, IP or MAC are skipped; a valid MAC is normalized to
/// `AA:BB:CC:DD:EE:FF`. Old ssh `user`/`bringup` fields are ignored.
pub fn load_pcs_from(path: &Path) -> Vec<PcConfig> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let items = if let Some(arr) = v.get("pcs").and_then(|p| p.as_array()) {
        arr
    } else if let Some(arr) = v.as_array() {
        arr
    } else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let Ok(mut pc) = serde_json::from_value::<PcConfig>(item.clone()) else {
            continue;
        };
        pc.name = pc.name.trim().to_string();
        pc.ip = pc.ip.trim().to_string();
        pc.mac = pc.mac.trim().to_string();
        pc.os = pc.os.trim().to_string();
        pc.tools = pc
            .tools
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        if let Some(norm) = crate::wake::normalize_mac(&pc.mac) {
            pc.mac = norm;
        }
        if pc.name.is_empty() && pc.ip.is_empty() && pc.mac.is_empty() {
            continue;
        }
        out.push(pc);
    }
    out
}

pub fn load_pcs() -> Vec<PcConfig> {
    load_pcs_from(&pcs_path())
}

/// Split one tool line into a program and arguments. Single and double quotes
/// group a path or argument with spaces. An unclosed quote is invalid.
pub fn parse_tool_line(line: &str) -> Option<ToolCommand> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in line.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                    has_token = true;
                } else if ch.is_whitespace() {
                    if has_token || !cur.is_empty() {
                        tokens.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                } else {
                    cur.push(ch);
                    has_token = true;
                }
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if has_token || !cur.is_empty() {
        tokens.push(cur);
    }
    let mut iter = tokens.into_iter();
    let program = iter.next()?;
    if program.trim().is_empty() {
        return None;
    }
    Some(ToolCommand {
        program,
        args: iter.collect(),
    })
}

/// Find the `pcs.json` entry for this PC: local IP first, then host name.
pub fn find_local_pc<'a>(
    pcs: &'a [PcConfig],
    local_ip: Option<&str>,
    hostname: &str,
) -> Option<&'a PcConfig> {
    if let Some(ip) = local_ip.map(str::trim).filter(|s| !s.is_empty())
        && let Some(pc) = pcs
            .iter()
            .find(|pc| !pc.ip.trim().is_empty() && pc.ip.trim() == ip)
    {
        return Some(pc);
    }
    let host = hostname.trim();
    if !host.is_empty()
        && let Some(pc) = pcs
            .iter()
            .find(|pc| !pc.name.trim().is_empty() && pc.name.trim().eq_ignore_ascii_case(host))
    {
        return Some(pc);
    }
    None
}

/// Plan and start this PC's tools once. Missing tools are skipped silently:
/// they get a result with `started = false` and no error. The caller logs one
/// line per result. Tests pass fake resolve/spawn closures, so no process runs.
pub fn launch_tools_from_config<R, S>(
    pcs: &[PcConfig],
    local_ip: Option<&str>,
    hostname: &str,
    enabled: bool,
    mut resolve: R,
    mut spawn: S,
) -> Vec<ToolLaunch>
where
    R: FnMut(&ToolCommand) -> Option<PathBuf>,
    S: FnMut(&PathBuf, &ToolCommand) -> Result<(), String>,
{
    if !enabled {
        return Vec::new();
    }
    let Some(pc) = find_local_pc(pcs, local_ip, hostname) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for raw in &pc.tools {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some(cmd) = parse_tool_line(line) else {
            out.push(ToolLaunch {
                line: line.to_string(),
                resolved: None,
                started: false,
                error: Some("bad command line".into()),
            });
            continue;
        };
        let Some(path) = resolve(&cmd) else {
            out.push(ToolLaunch {
                line: line.to_string(),
                resolved: None,
                started: false,
                error: None,
            });
            continue;
        };
        match spawn(&path, &cmd) {
            Ok(()) => out.push(ToolLaunch {
                line: line.to_string(),
                resolved: Some(path),
                started: true,
                error: None,
            }),
            Err(err) => out.push(ToolLaunch {
                line: line.to_string(),
                resolved: Some(path),
                started: false,
                error: Some(err),
            }),
        }
    }
    out
}

/// Expand `%VAR%`, `$VAR`, `${VAR}` and a leading `~` in one tool token.
pub fn expand_tool_text<F>(input: &str, home: Option<&str>, get: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let mut out = String::new();
    let mut rest = input;
    if let Some(h) = home
        && (rest == "~" || rest.starts_with("~/") || rest.starts_with("~\\"))
    {
        out.push_str(h);
        rest = if rest == "~" { "" } else { &rest[1..] };
    }
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            let mut name = String::new();
            while let Some(&n) = chars.peek() {
                if n == '%' {
                    break;
                }
                name.push(n);
                chars.next();
            }
            if chars.peek() == Some(&'%') {
                chars.next();
                if name.is_empty() {
                    out.push_str("%%");
                } else if let Some(v) = get(&name) {
                    out.push_str(&v);
                } else {
                    out.push('%');
                    out.push_str(&name);
                    out.push('%');
                }
            } else {
                out.push('%');
                out.push_str(&name);
            }
        } else if c == '$' {
            match chars.peek().copied() {
                Some('{') => {
                    chars.next();
                    let mut name = String::new();
                    for n in chars.by_ref() {
                        if n == '}' {
                            break;
                        }
                        name.push(n);
                    }
                    if let Some(v) = get(&name) {
                        out.push_str(&v);
                    } else {
                        out.push_str("${");
                        out.push_str(&name);
                        out.push('}');
                    }
                }
                Some(n) if n.is_ascii_alphabetic() || n == '_' => {
                    let mut name = String::new();
                    while let Some(&n) = chars.peek() {
                        if n.is_ascii_alphanumeric() || n == '_' {
                            name.push(n);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    if let Some(v) = get(&name) {
                        out.push_str(&v);
                    } else {
                        out.push('$');
                        out.push_str(&name);
                    }
                }
                _ => out.push('$'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn home_dir() -> Option<String> {
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok().filter(|s| !s.is_empty()))
}

fn expand_runtime(input: &str) -> String {
    let home = home_dir();
    expand_tool_text(input, home.as_deref(), |name| std::env::var(name).ok())
}

fn resolve_program(program: &str) -> Option<PathBuf> {
    let program = expand_runtime(program);
    let p = PathBuf::from(&program);
    let has_sep = program.contains('/') || program.contains('\\') || p.is_absolute();
    if has_sep {
        return p.is_file().then_some(p);
    }
    let path_var = std::env::var_os("PATH")?;
    let has_ext = p.extension().is_some();
    for dir in std::env::split_paths(&path_var) {
        if has_ext {
            let cand = dir.join(&program);
            if cand.is_file() {
                return Some(cand);
            }
            continue;
        }
        #[cfg(windows)]
        {
            let exts: Vec<String> = std::env::var("PATHEXT")
                .ok()
                .map(|s| {
                    s.split(';')
                        .map(|e| e.trim().to_string())
                        .filter(|e| !e.is_empty())
                        .collect()
                })
                .filter(|e: &Vec<String>| !e.is_empty())
                .unwrap_or_else(|| {
                    vec![".COM".into(), ".EXE".into(), ".BAT".into(), ".CMD".into()]
                });
            for ext in &exts {
                let mut name = program.clone();
                name.push_str(ext);
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
        #[cfg(not(windows))]
        {
            let cand = dir.join(&program);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn resolve_tool(cmd: &ToolCommand) -> Option<PathBuf> {
    resolve_program(&cmd.program)
}

fn spawn_tool(path: &Path, cmd: &ToolCommand) -> Result<(), String> {
    let (program, prefix) = crate::config::cli_invocation(path);
    let mut c = Command::new(&program);
    c.args(&prefix);
    for arg in &cmd.args {
        c.arg(expand_runtime(arg));
    }
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start {}: {}", path.display(), e))
}

/// Start this PC's listed tools once at BuffDeck launch. Runs inside the
/// existing startup path with no watcher, polling, timer or background thread.
/// Missing tools are skipped silently and get one line in the app log only.
pub fn start_on_launch(enabled: bool) {
    if !enabled {
        return;
    }
    let pcs = load_pcs();
    if pcs.is_empty() {
        return;
    }
    let local_ip = crate::config::local_ip();
    let hostname = crate::config::hostname();
    let results = launch_tools_from_config(
        &pcs,
        local_ip.as_deref(),
        &hostname,
        true,
        resolve_tool,
        |path, cmd| spawn_tool(path, cmd),
    );
    for r in results {
        let line = if r.started {
            format!("started {}", r.line)
        } else if let Some(err) = &r.error {
            format!("tool failed: {} ({})", r.line, err)
        } else {
            format!("tool missing, skipped: {}", r.line)
        };
        crate::log::log_line(crate::log::Level::Info, "tools", &line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn pc(name: &str, ip: &str, tools: &[&str]) -> PcConfig {
        PcConfig {
            name: name.into(),
            ip: ip.into(),
            mac: String::new(),
            os: String::new(),
            tools: tools.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn missing_tools_are_skipped_silently() {
        let pcs = vec![pc(
            "aurora13",
            "10.0.0.157",
            &[
                "lan-mouse",
                "gone-tool --flag",
                "helium-browser https://freecode.sh/",
            ],
        )];
        let mut started: Vec<(PathBuf, Vec<String>)> = Vec::new();
        let results = launch_tools_from_config(
            &pcs,
            Some("10.0.0.157"),
            "aurora13",
            true,
            |cmd| {
                if cmd.program == "gone-tool" {
                    None
                } else {
                    Some(PathBuf::from(cmd.program.clone()))
                }
            },
            |path, cmd| {
                started.push((path.to_path_buf(), cmd.args.clone()));
                Ok(())
            },
        );
        assert_eq!(started.len(), 2);
        assert_eq!(started[0].0, PathBuf::from("lan-mouse"));
        assert_eq!(started[1].0, PathBuf::from("helium-browser"));
        assert_eq!(started[1].1, vec!["https://freecode.sh/".to_string()]);
        assert_eq!(results.len(), 3);
        assert_eq!(results[1].line, "gone-tool --flag");
        assert!(!results[1].started);
        assert!(results[1].resolved.is_none());
        assert!(results[1].error.is_none());
    }

    #[test]
    fn empty_tool_list_does_nothing() {
        let pcs = vec![pc("ASUS", "10.0.0.184", &[])];
        let results = launch_tools_from_config(
            &pcs,
            Some("10.0.0.184"),
            "ASUS",
            true,
            |_| panic!("empty list must not resolve a tool"),
            |_, _| panic!("empty list must not start a tool"),
        );
        assert!(results.is_empty());
    }

    #[test]
    fn list_starts_each_command_exactly_once() {
        let pcs = vec![pc(
            "ASUS",
            "10.0.0.184",
            &[
                "\"C:\\Program Files\\Freebuff\\Freebuff.exe\" --minimized",
                "freecode",
            ],
        )];
        let mut calls: Vec<(PathBuf, Vec<String>)> = Vec::new();
        let results = launch_tools_from_config(
            &pcs,
            Some("10.0.0.184"),
            "ASUS",
            true,
            |cmd| Some(PathBuf::from(cmd.program.clone())),
            |path, cmd| {
                calls.push((path.to_path_buf(), cmd.args.clone()));
                Ok(())
            },
        );
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.started));
        assert_eq!(
            calls
                .iter()
                .filter(|(p, _)| p == &PathBuf::from("C:\\Program Files\\Freebuff\\Freebuff.exe"))
                .count(),
            1
        );
        assert_eq!(
            calls
                .iter()
                .filter(|(p, _)| p == &PathBuf::from("freecode"))
                .count(),
            1
        );
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1, vec!["--minimized".to_string()]);
        assert!(calls[1].1.is_empty());
    }

    #[test]
    fn pc_with_no_entry_starts_nothing() {
        let pcs = vec![pc("ASUS", "10.0.0.184", &["freecode"])];
        let results = launch_tools_from_config(
            &pcs,
            Some("10.0.0.99"),
            "other-pc",
            true,
            |_| panic!("no entry must not resolve a tool"),
            |_, _| panic!("no entry must not start a tool"),
        );
        assert!(results.is_empty());
    }

    #[test]
    fn disabled_setting_starts_nothing() {
        let pcs = vec![pc("ASUS", "10.0.0.184", &["freecode"])];
        let results = launch_tools_from_config(
            &pcs,
            Some("10.0.0.184"),
            "ASUS",
            false,
            |_| panic!("off setting must not resolve a tool"),
            |_, _| panic!("off setting must not start a tool"),
        );
        assert!(results.is_empty());
    }

    #[test]
    fn parse_tool_line_handles_quotes_and_arguments() {
        let cmd =
            parse_tool_line("\"C:\\Program Files\\Freebuff\\Freebuff.exe\" --minimized").unwrap();
        assert_eq!(cmd.program, "C:\\Program Files\\Freebuff\\Freebuff.exe");
        assert_eq!(cmd.args, vec!["--minimized".to_string()]);
        assert!(parse_tool_line("   ").is_none());
        assert!(parse_tool_line("\"unclosed").is_none());
    }

    #[test]
    fn local_pc_matches_by_ip_then_hostname() {
        let pcs = vec![
            pc("ASUS", "10.0.0.184", &["freecode"]),
            pc("aurora13", "10.0.0.157", &["lan-mouse"]),
            pc("legion", "", &["freebuff"]),
        ];
        assert_eq!(
            find_local_pc(&pcs, Some("10.0.0.157"), "host")
                .unwrap()
                .name,
            "aurora13"
        );
        assert_eq!(
            find_local_pc(&pcs, Some("10.0.0.99"), "LEGION")
                .unwrap()
                .name,
            "legion"
        );
        assert!(find_local_pc(&pcs, Some("10.0.0.99"), "unknown").is_none());
    }

    #[test]
    fn pcs_config_loads_tools_and_keeps_named_entry_without_ip_or_mac() {
        let dir = std::env::temp_dir().join(format!(
            "bd_tools_{}_{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pcs.json");
        assert!(load_pcs_from(&path).is_empty());
        fs::write(&path, "{ not json").unwrap();
        assert!(load_pcs_from(&path).is_empty());
        fs::write(
            &path,
            r#"{
              "version": 1,
              "pcs": [
                {"name": "ASUS", "ip": "10.0.0.184", "mac": "60-cf-84-a9-fa-a0", "os": "windows", "tools": ["freecode", "  Freebuff.exe  "], "user": "ignored", "bringup": "ignored"},
                {"name": "aurora13", "ip": "10.0.0.157", "mac": "", "os": "linux", "tools": ["lan-mouse"]},
                {"name": "legion", "ip": "", "mac": "", "os": "windows", "tools": ["Freebuff.exe"]},
                {"name": "", "ip": "", "mac": "", "os": "", "tools": ["skip-me"]}
              ]
            }"#,
        )
        .unwrap();
        let got = load_pcs_from(&path);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0].mac, "60:CF:84:A9:FA:A0");
        assert_eq!(
            got[0].tools,
            vec!["freecode".to_string(), "Freebuff.exe".to_string()]
        );
        assert_eq!(got[1].name, "aurora13");
        assert_eq!(got[1].tools, vec!["lan-mouse".to_string()]);
        assert_eq!(got[2].name, "legion");
        assert!(got[2].ip.is_empty());
        assert!(got[2].mac.is_empty());
        assert_eq!(got[2].tools, vec!["Freebuff.exe".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_tool_text_handles_home_and_env_vars() {
        let get = |name: &str| match name {
            "LOCALAPPDATA" => Some("C:\\Users\\B1NDL\\AppData\\Local".to_string()),
            "HOME" => Some("/home/aurora13".to_string()),
            _ => None,
        };
        assert_eq!(
            expand_tool_text("%LOCALAPPDATA%\\Programs\\Freebuff.exe", None, get),
            "C:\\Users\\B1NDL\\AppData\\Local\\Programs\\Freebuff.exe"
        );
        assert_eq!(
            expand_tool_text(
                "~/.local/bin/freebuff.AppImage",
                Some("/home/aurora13"),
                get
            ),
            "/home/aurora13/.local/bin/freebuff.AppImage"
        );
        assert_eq!(
            expand_tool_text("$HOME/bin/freecode", None, get),
            "/home/aurora13/bin/freecode"
        );
    }
}
