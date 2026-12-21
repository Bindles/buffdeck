use super::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchSpec {
    pub kind: LaunchKind,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchDecision {
    Launch(LaunchSpec),
    /// Slot is off, reserved, or read-only; no process may start.
    Parked(String),
    /// Slot cannot launch (missing binary, missing ack, bad command).
    Refused(String),
}

#[derive(Clone, Debug)]
pub struct LaunchContext {
    pub path_env: String,
    pub path_extra: Vec<PathBuf>,
    pub buffdeck_home: PathBuf,
    pub freebuff_ack: bool,
}

impl LaunchContext {
    pub fn from_env() -> Self {
        let path_env = std::env::var("PATH").unwrap_or_default();
        let buffdeck_home = std::env::var_os("BUFFDECK_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            path_env,
            path_extra: Vec::new(),
            buffdeck_home,
            freebuff_ack: false,
        }
    }
}

/// Find an executable in the given PATH string plus optional extra folders.
/// Never runs a shell and never reads credential files.
pub fn find_on_path(command: &str, path_env: &str, extra: &[PathBuf]) -> Option<PathBuf> {
    let cmd = command.trim();
    if cmd.is_empty() {
        return None;
    }
    let p = Path::new(cmd);
    if p.is_absolute() || cmd.contains('/') || cmd.contains('\\') {
        return is_executable(p).then(|| p.to_path_buf());
    }
    let sep = if cfg!(windows) { ';' } else { ':' };
    let names: Vec<String> = if cfg!(windows) {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT".into());
        let mut v = vec![cmd.to_string()];
        for e in exts.split(';').filter(|e| !e.trim().is_empty()) {
            v.push(format!("{}{}", cmd, e.to_ascii_lowercase()));
        }
        v
    } else {
        vec![cmd.to_string()]
    };
    let dirs: Vec<PathBuf> = extra
        .iter()
        .cloned()
        .chain(
            path_env
                .split(sep)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        )
        .collect();
    for dir in dirs {
        for name in &names {
            let cand = dir.join(name);
            if is_executable(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file()
}

/// Pure builder for per-provider isolated config/data env vars under
/// `<buffdeck_home>/providers/<alias>/`. On Windows it also points APPDATA,
/// LOCALAPPDATA, and USERPROFILE at private folders (`win/roaming`, `win/local`,
/// `win/home`). Isolation is best-effort: a provider that ignores these vars
/// still shares the real profile (see docs/WORKFLOW-PRESETS.md).
pub fn isolated_env_vars(base: &Path, alias: &str, is_windows: bool) -> Vec<(String, String)> {
    let root = base.join("providers").join(alias);
    let mut out: Vec<(String, String)> = [
        ("XDG_CONFIG_HOME", root.join("config")),
        ("XDG_DATA_HOME", root.join("data")),
        ("XDG_CACHE_HOME", root.join("cache")),
        ("XDG_STATE_HOME", root.join("state")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string_lossy().to_string()))
    .collect();
    if is_windows {
        let win = root.join("win");
        for (k, sub) in [
            ("APPDATA", "roaming"),
            ("LOCALAPPDATA", "local"),
            ("USERPROFILE", "home"),
        ] {
            out.push((k.to_string(), win.join(sub).to_string_lossy().to_string()));
        }
    }
    out
}

/// Build the per-provider isolated config/data env vars under
/// `<buffdeck_home>/providers/<alias>/`.
pub fn isolated_xdg_env(provider: ProviderId, buffdeck_home: &Path) -> Vec<(String, String)> {
    isolated_env_vars(buffdeck_home, provider.alias(), cfg!(windows))
}

/// Resolve the launch decision for a slot using the configured adapters.
/// Pure with respect to the filesystem except executable checks.
pub fn launch_decision(slot: &ProviderSlot, cwd: &str, ctx: &LaunchContext) -> LaunchDecision {
    if slot.provider == ProviderId::Reserved {
        return LaunchDecision::Parked(
            "Reserved slot is off until a future verified provider is added".into(),
        );
    }
    if !slot.enabled {
        return LaunchDecision::Parked(format!("{} is off", slot.label));
    }
    match slot.provider {
        ProviderId::FreebuffCli => freebuff::launch_decision_cli(slot, cwd, ctx),
        ProviderId::FreebuffDesktop => freebuff::launch_decision_desktop(slot),
        ProviderId::OpenCode => opencode::launch_decision(slot, cwd, ctx),
        ProviderId::Kilo => kilo::launch_decision(slot, cwd, ctx),
        ProviderId::Antigravity => antigravity::launch_decision(slot, cwd, ctx),
        ProviderId::JunieLite => junie::launch_decision(slot, cwd, ctx),
        ProviderId::LocalByok => byok::launch_decision(slot, cwd, ctx),
        ProviderId::Reserved => unreachable!(),
    }
}

/// Provider model hint line: the slot's model preference plus the
/// cost-efficiency effort policy (medium default/explore, high deep only,
/// max/ultra reserved).
pub fn model_hint_line(slot: &ProviderSlot) -> String {
    crate::effort::model_hint(&slot.model_preference)
}

/// Short per-slot model hint for the CONFIG card (policy shown once above).
pub fn model_hint_short_line(slot: &ProviderSlot) -> String {
    crate::effort::model_hint_short(&slot.model_preference)
}

/// True for slots with a model preference the user can edit and a CLI that
/// may offer `/reasoning`: Freebuff CLI, OpenCode, Kilo, Antigravity, Junie.
/// The Desktop monitor, Local/BYOK command slot, and Reserved slot have none.
pub fn shows_model_hint(slot: &ProviderSlot) -> bool {
    matches!(
        slot.provider,
        ProviderId::FreebuffCli
            | ProviderId::OpenCode
            | ProviderId::Kilo
            | ProviderId::Antigravity
            | ProviderId::JunieLite
    )
}

/// Split a user command line into program + args without invoking a shell.
pub fn split_command(raw: &str) -> Option<(String, Vec<String>)> {
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.trim().chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    parts.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if quote.is_some() {
        return None;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    let program = parts.first()?.clone();
    Some((program, parts.into_iter().skip(1).collect()))
}
