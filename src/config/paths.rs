//! Home and settings paths, working-folder helpers.

use std::fs;
use std::path::PathBuf;

pub fn home_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    // Windows desktop launches have no HOME; use the profile folder.
    #[cfg(windows)]
    if let Some(v) = std::env::var_os("USERPROFILE")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    PathBuf::from("/")
}

pub fn buffdeck_home() -> PathBuf {
    if let Some(v) = std::env::var_os("BUFFDECK_HOME")
        && !v.is_empty()
    {
        return PathBuf::from(v);
    }
    home_dir().join(".config").join("buffdeck")
}

pub fn settings_path() -> PathBuf {
    buffdeck_home().join("settings.json")
}

pub fn clean_cwd(input: &str) -> String {
    let mut s = input.trim().to_string();
    if s.is_empty() {
        return default_cwd();
    }
    if s == "~" {
        return home_dir().to_string_lossy().to_string();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        s = home_dir().join(rest).to_string_lossy().to_string();
    }
    let p = PathBuf::from(&s);
    let p = crate::platform::strip_win_prefix(fs::canonicalize(&p).unwrap_or(p));
    p.to_string_lossy().to_string()
}

pub fn default_cwd() -> String {
    let work = home_dir().join("Work");
    if work.is_dir() {
        work.to_string_lossy().to_string()
    } else {
        home_dir().to_string_lossy().to_string()
    }
}
