use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn git_dir(hub: &Path) -> Option<PathBuf> {
    let dot = hub.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let rest = text.trim().strip_prefix("gitdir:")?.trim();
    let path = Path::new(rest);
    Some(if path.is_absolute() {
        path.to_path_buf()
    } else {
        hub.join(path)
    })
}

fn is_hub(path: &Path) -> bool {
    path.is_dir()
        && (path.join("messages").is_dir()
            || path.join("receipts").is_dir()
            || path.join("notes").is_dir()
            || path.join(".git").exists())
}

pub(super) fn path_a2a_bin() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join("a2a");
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join("a2a.exe");
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

/// Find the mailbox clone: `A2A_HUB`, common clone paths, or the clone that
/// holds the `a2a` executable on `PATH`.
pub fn resolve_hub() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("A2A_HUB") {
        let p = PathBuf::from(raw.trim());
        if is_hub(&p) {
            return Some(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        for rel in ["Projects/agent2agent", "agent2agent"] {
            let p = home.join(rel);
            if is_hub(&p) {
                return Some(p);
            }
        }
    }
    let bin = path_a2a_bin()?;
    let real = fs::canonicalize(&bin).unwrap_or(bin);
    let parent = real.parent()?.to_path_buf();
    is_hub(&parent).then_some(parent)
}

pub(super) fn normalize_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

fn agent_from_git_config(hub: &Path) -> Option<String> {
    let git = git_dir(hub)?;
    let text = fs::read_to_string(git.join("config")).ok()?;
    let mut in_a2a = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim();
            in_a2a = section.eq_ignore_ascii_case("a2a")
                || section.to_ascii_lowercase().starts_with("a2a ");
            continue;
        }
        if !in_a2a {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("agent")
        {
            let v = value.trim().trim_matches('"');
            if !v.is_empty() {
                return Some(normalize_name(v));
            }
        }
    }
    None
}

fn fallback_agent() -> String {
    let host = crate::config::hostname();
    let name: String = host
        .split('.')
        .next()
        .unwrap_or("agent")
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    if name.is_empty() {
        "agent".into()
    } else {
        name.chars().take(40).collect()
    }
}

pub fn effective_agent(hub: &Path, override_name: Option<&str>) -> String {
    if let Some(a) = override_name.filter(|a| !a.trim().is_empty()) {
        return normalize_name(a);
    }
    if let Ok(raw) = std::env::var("A2A_AGENT")
        && !raw.trim().is_empty()
    {
        return normalize_name(&raw);
    }
    agent_from_git_config(hub).unwrap_or_else(fallback_agent)
}
