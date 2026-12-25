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

fn first_two_bytes(path: &Path) -> Option<[u8; 2]> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    let mut buf = [0u8; 2];
    file.read_exact(&mut buf).ok().map(|_| buf)
}

/// Why an extensionless `a2a` file cannot run on Windows, or None if it is an
/// MZ executable. A `#!` file is a script, not a native Windows program.
pub(super) fn windows_extensionless_error(path: &Path) -> Option<String> {
    match first_two_bytes(path) {
        Some([b'M', b'Z']) => None,
        Some([b'#', b'!']) => Some(format!(
            "a2a found at {} is a shell script and cannot run on Windows. Install a2a.exe or a Windows launcher (a2a.cmd or a2a.bat) on PATH, or set A2A_BIN.",
            path.display()
        )),
        _ => Some(format!(
            "a2a found at {} is not a Windows executable (no MZ header). Install a2a.exe or a Windows launcher (a2a.cmd or a2a.bat) on PATH, or set A2A_BIN.",
            path.display()
        )),
    }
}

/// Pick the a2a program from PATH-like folders. Windows executable extensions
/// win over an extensionless file in any folder first. On Windows an
/// extensionless file must start with MZ; `#!` scripts are skipped with a clear
/// reason. On non-Windows the first extensionless file is accepted as before.
pub(super) fn find_a2a_in_dirs<I>(dirs: I, windows: bool) -> Result<Option<PathBuf>, String>
where
    I: IntoIterator<Item = PathBuf>,
{
    let dirs: Vec<PathBuf> = dirs.into_iter().collect();
    for dir in &dirs {
        for name in ["a2a.exe", "a2a.cmd", "a2a.bat"] {
            let cand = dir.join(name);
            if cand.is_file() {
                return Ok(Some(cand));
            }
        }
    }
    let mut script_err: Option<String> = None;
    let mut other_err: Option<String> = None;
    for dir in &dirs {
        let cand = dir.join("a2a");
        if !cand.is_file() {
            continue;
        }
        if !windows {
            return Ok(Some(cand));
        }
        match windows_extensionless_error(&cand) {
            None => return Ok(Some(cand)),
            Some(msg) => {
                if first_two_bytes(&cand) == Some(*b"#!") {
                    if script_err.is_none() {
                        script_err = Some(msg);
                    }
                } else if other_err.is_none() {
                    other_err = Some(msg);
                }
            }
        }
    }
    if let Some(err) = script_err {
        Err(err)
    } else if let Some(err) = other_err {
        Err(err)
    } else {
        Ok(None)
    }
}

pub(super) fn path_a2a_bin() -> Result<Option<PathBuf>, String> {
    let Some(path) = std::env::var_os("PATH") else {
        return Ok(None);
    };
    find_a2a_in_dirs(std::env::split_paths(&path), cfg!(windows))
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
    let Ok(Some(bin)) = path_a2a_bin() else {
        return None;
    };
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
