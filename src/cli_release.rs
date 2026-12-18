//! CLI release manifest, installed version detection, and SHA-256 verification
//! (ROADMAP item 23). A version bump is a one-line data change in
//! `cli-release.json`; the built-in default matches the pinned CLI.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Pinned Freebuff CLI version, URL, and checksum (same values as the installer).
pub const DEFAULT_VERSION: &str = "0.2.39";
pub const DEFAULT_URL: &str =
    "https://codebuff.com/api/releases/download/0.2.39/freebuff-linux-x64.tar.gz";
pub const DEFAULT_SHA256: &str = "838488035fc9af0fc3f032088db4334b5a1493e3476339e6c0a445d4880fa16d";

/// How long a detected CLI version stays cached when the binary is unchanged.
pub const VERSION_CACHE_TTL_MS: i64 = 6 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliRelease {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

/// Path of the optional release manifest in the BuffDeck home folder.
pub fn manifest_path() -> PathBuf {
    crate::config::buffdeck_home().join("cli-release.json")
}

/// Built-in manifest with the current pinned CLI release.
pub fn default_manifest() -> CliRelease {
    CliRelease {
        version: DEFAULT_VERSION.to_string(),
        url: DEFAULT_URL.to_string(),
        sha256: DEFAULT_SHA256.to_string(),
    }
}

/// Parse and validate a manifest. Version must be a dotted number, URL must be
/// http(s), and the SHA-256 must be 64 hex characters (stored lowercase).
pub fn parse_manifest(text: &str) -> Result<CliRelease, String> {
    let mut r: CliRelease =
        serde_json::from_str(text).map_err(|e| format!("invalid manifest JSON: {}", e))?;
    r.version = r.version.trim().to_string();
    r.url = r.url.trim().to_string();
    r.sha256 = r.sha256.trim().to_ascii_lowercase();
    if parse_version(&r.version).is_none() {
        return Err(format!("invalid version in manifest: '{}'", r.version));
    }
    if !(r.url.starts_with("https://") || r.url.starts_with("http://")) {
        return Err(format!("invalid url in manifest: '{}'", r.url));
    }
    if r.sha256.len() != 64 || !r.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("invalid sha256 in manifest: '{}'", r.sha256));
    }
    Ok(r)
}

/// Load the manifest from `<buffdeck_home>/cli-release.json`; a missing file
/// uses the built-in default, a corrupt file is an error.
pub fn load_manifest() -> Result<CliRelease, String> {
    let path = manifest_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_manifest(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(default_manifest()),
        Err(e) => Err(format!("cannot read {}: {}", path.display(), e)),
    }
}

/// Parse "v0.2.39", "0.2.39" or "0.2.39-beta+meta" into (major, minor, patch).
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s
        .strip_prefix('v')
        .or_else(|| s.strip_prefix('V'))
        .unwrap_or(s);
    let core = s.split(['-', '+']).next().unwrap_or("");
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = match parts.next() {
        Some(p) => p.parse::<u64>().ok()?,
        None => 0,
    };
    let patch = match parts.next() {
        Some(p) => p.parse::<u64>().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// True when `candidate` is newer than `installed`. An unparseable installed
/// version counts as older, so an update is offered.
pub fn is_newer(installed: &str, candidate: &str) -> bool {
    let Some(cand) = parse_version(candidate) else {
        return false;
    };
    match parse_version(installed) {
        Some(inst) => cand > inst,
        None => true,
    }
}

fn with_v(s: &str) -> String {
    let s = s.trim();
    if s.starts_with('v') || s.starts_with('V') {
        format!("v{}", &s[1..])
    } else {
        format!("v{}", s)
    }
}

/// Config status text: `v0.2.39 · up to date`, `v0.2.39 · update available
/// v0.2.40`, or `unknown · update available v0.2.40`.
pub fn version_text(installed: Option<&str>, manifest: &CliRelease) -> String {
    let cand = with_v(&manifest.version);
    match installed.filter(|v| parse_version(v).is_some()) {
        Some(v) if is_newer(v, &manifest.version) => {
            format!("{} · update available {}", with_v(v), cand)
        }
        Some(v) => format!("{} · up to date", with_v(v)),
        None => format!("unknown · update available {}", cand),
    }
}

/// Extract the first dotted version token from version command output.
fn extract_version(text: &str) -> Option<String> {
    for raw in text.split(|c: char| {
        c.is_whitespace() || matches!(c, ',' | '(' | ')' | ':' | ';' | '[' | ']' | '=')
    }) {
        let token = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        if token.is_empty() {
            continue;
        }
        if parse_version(token).is_some() {
            let t = token
                .strip_prefix('v')
                .or_else(|| token.strip_prefix('V'))
                .unwrap_or(token);
            return Some(t.trim_end_matches('.').to_string());
        }
    }
    None
}

/// Run `<cli_bin> --version` with a 2 second timeout and return `vX.Y.Z`.
pub fn detect_version(cli_bin: &Path) -> Option<String> {
    if !cli_bin.is_file() {
        return None;
    }
    let child = std::process::Command::new(cli_bin)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let out = child.wait_with_output().ok();
        let _ = tx.send(out);
    });
    // Background callers only need a short wait; 4 s keeps a loaded machine from
    // turning a slow version print into `unknown`.
    let out = match rx.recv_timeout(Duration::from_secs(4)) {
        Ok(out) => out,
        Err(_) => {
            if !handle.is_finished() {
                unsafe {
                    libc::kill(pid as i32, libc::SIGKILL);
                }
            }
            let _ = handle.join();
            return None;
        }
    };
    let _ = handle.join();
    let out = out?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    extract_version(&text).map(|v| format!("v{}", v))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct VersionCache {
    #[serde(default)]
    path: String,
    #[serde(default)]
    mtime_ms: i64,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    checked_at: i64,
}

fn file_mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Cached `detect_version` in `cache_file`: re-runs only when the CLI path or
/// modification time changed, or the cached result is older than `ttl_ms`.
pub fn cached_version(
    cache_file: &Path,
    cli_bin: &Path,
    ttl_ms: i64,
    now_ms: i64,
) -> Option<String> {
    let path_str = cli_bin.to_string_lossy().to_string();
    let mtime = file_mtime_ms(cli_bin);
    if let Ok(text) = std::fs::read_to_string(cache_file)
        && let Ok(c) = serde_json::from_str::<VersionCache>(&text)
        && c.path == path_str
        && c.mtime_ms == mtime
        && now_ms >= c.checked_at
        && now_ms - c.checked_at < ttl_ms
    {
        return c.version;
    }
    let version = detect_version(cli_bin);
    let cache = VersionCache {
        path: path_str,
        mtime_ms: mtime,
        version: version.clone(),
        checked_at: now_ms,
    };
    if let Some(parent) = cache_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&cache) {
        let tmp = cache_file.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, cache_file);
        }
    }
    version
}

/// True when `data` hashes to `expected_hex` (case-insensitive).
#[allow(dead_code)]
pub fn verify_bytes(data: &[u8], expected_hex: &str) -> bool {
    let expected = expected_hex.trim().to_ascii_lowercase();
    !expected.is_empty() && crate::peers::sha256_hex(data) == expected
}

/// Check a file against an expected SHA-256 hex string.
pub fn verify_file(path: &Path, expected_hex: &str) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("cannot read {}: {}", path.display(), e))?;
    let expected = expected_hex.trim().to_ascii_lowercase();
    let got = crate::peers::sha256_hex(&data);
    if got == expected {
        Ok(())
    } else {
        Err(format!(
            "SHA-256 mismatch: expected {}, got {}",
            expected, got
        ))
    }
}

/// Clear message for an update attempt while tabs are running.
pub fn update_refusal(running_tabs: usize) -> Option<&'static str> {
    if running_tabs > 0 {
        Some("Stop the running tabs before updating the CLI.")
    } else {
        None
    }
}

/// Path of the kept previous CLI binary (`<cli_bin>.prev`).
pub fn prev_path(cli_bin: &Path) -> PathBuf {
    let mut s = cli_bin.as_os_str().to_os_string();
    s.push(".prev");
    PathBuf::from(s)
}

fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(src, dst)
                .map_err(|e| format!("cannot copy to {}: {}", dst.display(), e))?;
            let _ = std::fs::remove_file(src);
            Ok(())
        }
    }
}

/// Keep the current CLI binary as `freebuff.prev`, then move `new_bin` into place.
pub fn swap_with_prev(new_bin: &Path, cli_bin: &Path) -> Result<(), String> {
    if !new_bin.is_file() {
        return Err(format!("new CLI binary not found: {}", new_bin.display()));
    }
    if cli_bin.is_file() {
        let prev = prev_path(cli_bin);
        std::fs::copy(cli_bin, &prev)
            .map_err(|e| format!("cannot keep previous CLI at {}: {}", prev.display(), e))?;
    }
    move_file(new_bin, cli_bin)
}

/// Restore the kept `freebuff.prev` over `cli_bin`.
pub fn rollback(cli_bin: &Path) -> Result<(), String> {
    let prev = prev_path(cli_bin);
    if !prev.is_file() {
        return Err("no previous CLI binary to roll back to".to_string());
    }
    let tmp = prev.with_extension("rollback.tmp");
    std::fs::copy(&prev, &tmp).map_err(|e| format!("cannot copy previous CLI: {}", e))?;
    move_file(&tmp, cli_bin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bd_cli_release_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn manifest_parse_and_validate() {
        let ok = r#"{"version":"0.2.40","url":"https://example.com/cli.tgz","sha256":"ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789","extra":true}"#;
        let r = parse_manifest(ok).expect("valid manifest");
        assert_eq!(r.version, "0.2.40");
        assert_eq!(
            r.sha256,
            "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"
        );
        assert!(
            parse_manifest(r#"{"version":"0.2.40","url":"ftp://x/cli.tgz","sha256":"aa"}"#)
                .is_err()
        );
        assert!(
            parse_manifest(r#"{"version":"0.2.40","url":"https://x/cli.tgz","sha256":"zz"}"#)
                .is_err()
        );
        assert!(parse_manifest(r#"{"version":"bad!","url":"https://x/cli.tgz","sha256":"838488035fc9af0fc3f032088db4334b5a1493e3476339e6c0a445d4880fa16d"}"#).is_err());
        assert!(parse_manifest("not json").is_err());
        let d = default_manifest();
        assert_eq!(d.version, DEFAULT_VERSION);
        assert_eq!(d.url, DEFAULT_URL);
        assert_eq!(d.sha256, DEFAULT_SHA256);
        assert!(parse_manifest(&serde_json::to_string(&d).unwrap()).is_ok());
    }

    #[test]
    fn version_parse_and_compare() {
        assert_eq!(parse_version("v0.2.39"), Some((0, 2, 39)));
        assert_eq!(parse_version("0.2.39"), Some((0, 2, 39)));
        assert_eq!(parse_version("0.2.39-beta+meta"), Some((0, 2, 39)));
        assert_eq!(parse_version("1.0"), Some((1, 0, 0)));
        assert_eq!(parse_version("v1"), Some((1, 0, 0)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("0.2.39", "0.2.40"));
        assert!(!is_newer("0.2.40", "0.2.39"));
        assert!(!is_newer("0.2.39", "0.2.39"));
        assert!(!is_newer("0.2.40", "0.2.40-b"));
        assert!(is_newer("nonsense", "0.2.40"));
        assert!(!is_newer("0.2.39", "nonsense"));
    }

    #[test]
    fn version_text_matches_manifest() {
        let m = CliRelease {
            version: "0.2.39".into(),
            url: DEFAULT_URL.into(),
            sha256: DEFAULT_SHA256.into(),
        };
        assert_eq!(version_text(Some("v0.2.39"), &m), "v0.2.39 · up to date");
        assert_eq!(
            version_text(Some("0.2.38"), &m),
            "v0.2.38 · update available v0.2.39"
        );
        assert_eq!(version_text(None, &m), "unknown · update available v0.2.39");
        let m2 = CliRelease {
            version: "0.2.40".into(),
            ..m
        };
        assert_eq!(
            version_text(Some("0.2.39"), &m2),
            "v0.2.39 · update available v0.2.40"
        );
    }

    #[test]
    fn detect_version_runs_the_binary() {
        let d = tmp("detect");
        let good = script(&d, "good", "#!/bin/sh\necho \"freebuff 0.2.39\"\n");
        assert_eq!(detect_version(&good), Some("v0.2.39".to_string()));
        let stderr = script(
            &d,
            "stderr",
            "#!/bin/sh\necho \"freebuff version v1.2.3 (abc)\" >&2\nexit 0\n",
        );
        assert_eq!(detect_version(&stderr), Some("v1.2.3".to_string()));
        let bad = script(&d, "bad", "#!/bin/sh\necho hello\n");
        assert_eq!(detect_version(&bad), None);
        assert_eq!(detect_version(&d.join("missing")), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn cached_version_reuses_cache_and_refreshes() {
        let d = tmp("cache");
        let counter = d.join("count");
        let cli = script(
            &d,
            "freebuff",
            &format!(
                "#!/bin/sh\necho x >> \"{}\"\necho \"freebuff 0.2.39\"\n",
                counter.display()
            ),
        );
        let cache = d.join("cli_version.json");
        let count = || {
            std::fs::read_to_string(&counter)
                .unwrap_or_default()
                .lines()
                .count()
        };
        assert_eq!(
            cached_version(&cache, &cli, 10_000, 1_000),
            Some("v0.2.39".to_string())
        );
        assert_eq!(count(), 1);
        // Same binary and fresh cache: no new run.
        assert_eq!(
            cached_version(&cache, &cli, 10_000, 5_000),
            Some("v0.2.39".to_string())
        );
        assert_eq!(count(), 1);
        // Past the TTL: detect again.
        assert_eq!(
            cached_version(&cache, &cli, 10_000, 12_000),
            Some("v0.2.39".to_string())
        );
        assert_eq!(count(), 2);
        // Changed binary (new mtime and output): detect again.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(
            &cli,
            format!(
                "#!/bin/sh\necho x >> \"{}\"\necho \"freebuff 0.2.40\"\n",
                counter.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            cached_version(&cache, &cli, 10_000, 12_500),
            Some("v0.2.40".to_string())
        );
        assert_eq!(count(), 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sha256_verify_bytes_and_file() {
        // SHA-256("hello")
        let hello = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(verify_bytes(b"hello", hello));
        assert!(verify_bytes(b"hello", &hello.to_uppercase()));
        assert!(!verify_bytes(b"hellp", hello));
        assert!(!verify_bytes(b"hello", ""));
        let d = tmp("verify");
        let f = d.join("cli.tgz");
        std::fs::write(&f, b"hello").unwrap();
        assert!(verify_file(&f, hello).is_ok());
        let err = verify_file(&f, DEFAULT_SHA256).expect_err("mismatch");
        assert!(err.contains("SHA-256 mismatch"), "{}", err);
        assert!(verify_file(&d.join("missing"), hello).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn update_refusal_and_swap_rollback() {
        assert!(update_refusal(0).is_none());
        assert!(update_refusal(2).unwrap().contains("Stop the running tabs"));
        let d = tmp("swap");
        let cli = d.join("freebuff");
        let new_bin = d.join("freebuff.new");
        std::fs::write(&cli, b"old").unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(prev_path(&cli), d.join("freebuff.prev"));
        // Missing new binary is refused and changes nothing.
        assert!(swap_with_prev(&new_bin, &cli).is_err());
        assert_eq!(std::fs::read(&cli).unwrap(), b"old");
        std::fs::write(&new_bin, b"new").unwrap();
        std::fs::set_permissions(&new_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        swap_with_prev(&new_bin, &cli).unwrap();
        assert_eq!(std::fs::read(&cli).unwrap(), b"new");
        assert_eq!(std::fs::read(prev_path(&cli)).unwrap(), b"old");
        assert!(!new_bin.exists());
        rollback(&cli).unwrap();
        assert_eq!(std::fs::read(&cli).unwrap(), b"old");
        assert!(prev_path(&cli).exists());
        let d2 = tmp("swap2");
        let cli2 = d2.join("freebuff");
        assert!(rollback(&cli2).is_err());
        let new2 = d2.join("incoming");
        std::fs::write(&new2, b"fresh").unwrap();
        swap_with_prev(&new2, &cli2).unwrap();
        assert_eq!(std::fs::read(&cli2).unwrap(), b"fresh");
        assert!(!prev_path(&cli2).exists());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }
}
