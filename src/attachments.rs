//! Message attachments: file validation, inbox layout, prompt text, and cleanup.
//!
//! A sender passes local paths to [`check_files`]. Each file keeps its path on
//! the sender side but travels under a plain wire name (its last path
//! component). On the receiving PC the file lands at
//! `<buffdeck_home>/inbox/<message-id>/<name>`, so every wire name and message
//! id is validated to be a single safe component before a path is built.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// At most this many files per message.
pub const MAX_FILES: usize = 5;
/// Largest allowed size of one attached file (25 MB).
pub const MAX_FILE_BYTES: u64 = 25 * 1024 * 1024;
/// Default inbox lifetime (7 days).
pub const MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// One checked attachment: the local path, the plain wire name, and the size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRef {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
}

/// Check a wire file name: it must be one plain component. Slashes, backslashes,
/// NUL bytes, `.`, `..`, and the empty string are rejected.
pub fn check_name(name: &str) -> Result<(), String> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0');
    if bad {
        let shown = if name.is_empty() { "(empty)" } else { name };
        return Err(format!("invalid file name: {}", shown));
    }
    Ok(())
}

/// Return the plain file name of a wire path. The path must be a single plain
/// component: `diff.patch` passes; `../x`, `a/../b`, `sub/x`, and `/etc/passwd`
/// are rejected.
#[allow(dead_code)]
pub fn plain_name(path: &Path) -> Result<String, String> {
    let raw = path.as_os_str().to_string_lossy();
    let mut parts = path.components();
    let single = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    if !single {
        let shown = if raw.is_empty() { "(empty)" } else { &raw };
        return Err(format!("invalid file name: {}", shown));
    }
    let name = raw.to_string();
    check_name(&name)?;
    Ok(name)
}

/// Return the wire name for a local path: the last component, checked with
/// [`check_name`]. Local folders are allowed on the sender side; the name
/// never carries a directory part.
pub fn wire_name(path: &Path) -> Result<String, String> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(format!("invalid file name: {}", path.display()));
    };
    check_name(name)?;
    Ok(name.to_string())
}

/// Validate the files for one outgoing message. Refuses more than 5 files,
/// missing paths, directories, files over 25 MB, and invalid names. Order is
/// preserved.
pub fn check_files(paths: &[PathBuf]) -> Result<Vec<FileRef>, String> {
    if paths.len() > MAX_FILES {
        return Err(format!("at most {} files", MAX_FILES));
    }
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let name = wire_name(path)?;
        let meta = fs::metadata(path).map_err(|_| format!("file not found: {}", path.display()))?;
        if !meta.is_file() {
            return Err(format!("not a file: {}", path.display()));
        }
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("{} is larger than 25 MB", name));
        }
        out.push(FileRef {
            path: path.clone(),
            name,
            size: meta.len(),
        });
    }
    Ok(out)
}

/// A message id becomes one folder name inside `<home>/inbox`, so only plain
/// safe characters are accepted.
pub fn valid_message_id(id: &str) -> bool {
    !id.is_empty()
        && id != "."
        && id != ".."
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Inbox folder of one message: `<home>/inbox/<message-id>`.
pub fn inbox_dir(home: &Path, message_id: &str) -> Result<PathBuf, String> {
    if !valid_message_id(message_id) {
        return Err(format!("invalid message id: {}", message_id));
    }
    Ok(home.join("inbox").join(message_id))
}

/// Path of one attached file on the receiving PC. Both parts are validated, so
/// the result always stays inside the message's inbox folder.
pub fn inbox_path(home: &Path, message_id: &str, name: &str) -> Result<PathBuf, String> {
    check_name(name)?;
    Ok(inbox_dir(home, message_id)?.join(name))
}

/// Short human size text: `512 B`, `1.2 KB`, `25.0 MB`, `1.0 GB`.
pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

/// Text added after the message text so the agent can read the attached files.
/// Empty when there are no files. The paths do not count toward the message
/// text limit.
pub fn prompt_suffix(files: &[FileRef], inbox_dir: &Path) -> String {
    if files.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = files
        .iter()
        .map(|f| {
            format!(
                "- {} ({})",
                inbox_dir.join(&f.name).display(),
                human_size(f.size)
            )
        })
        .collect();
    format!("\n\nAttached files:\n{}", lines.join("\n"))
}

/// Plain list of the inbox paths, one per line, for a COPY PATH action.
#[allow(dead_code)]
pub fn copy_path_text(files: &[FileRef], inbox_dir: &Path) -> String {
    files
        .iter()
        .map(|f| inbox_dir.join(&f.name).display().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn dir_mtime_ms(path: &Path) -> Option<i64> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(
        modified
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    )
}

/// Remove message folders under `<home>/inbox` whose modified time is older
/// than `max_age_ms` (zero or negative uses [`MAX_AGE_MS`]). Files at the top
/// level and missing folders are ignored. Returns the removed paths in sorted
/// order.
pub fn cleanup_expired(inbox_root: &Path, now_ms: i64, max_age_ms: i64) -> Vec<PathBuf> {
    let max_age = if max_age_ms > 0 {
        max_age_ms
    } else {
        MAX_AGE_MS
    };
    let now = if now_ms > 0 { now_ms } else { system_now_ms() };
    let Ok(entries) = fs::read_dir(inbox_root) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let Some(mtime) = dir_mtime_ms(&path) else {
            continue;
        };
        if now.saturating_sub(mtime) > max_age && fs::remove_dir_all(&path).is_ok() {
            removed.push(path);
        }
    }
    removed.sort();
    removed
}

/// Remove one message's inbox folder. `Ok(false)` when it does not exist.
pub fn cleanup_message(inbox_root: &Path, message_id: &str) -> Result<bool, String> {
    if !valid_message_id(message_id) {
        return Err(format!("invalid message id: {}", message_id));
    }
    let dir = inbox_root.join(message_id);
    if !dir.is_dir() {
        return Ok(false);
    }
    fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("bd_att_{}_{}_{}", tag, std::process::id(), nanos));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut f = fs::File::create(path).unwrap();
        f.write_all(bytes).unwrap();
    }

    #[test]
    fn check_name_rejects_bad_names() {
        for bad in ["", ".", "..", "../x", "a/b", "/abs", "a\\b", "x\0y"] {
            assert!(check_name(bad).is_err(), "{} must be refused", bad);
        }
        for ok in ["diff.patch", "build log.txt", "a-b_c.tar.gz", ".hidden"] {
            assert!(check_name(ok).is_ok(), "{} must be allowed", ok);
        }
        let err = check_name("../x").unwrap_err();
        assert!(err.starts_with("invalid file name: "));
        assert!(err.contains("../x"));
    }

    #[test]
    fn plain_name_requires_single_component() {
        assert_eq!(plain_name(Path::new("diff.patch")).unwrap(), "diff.patch");
        for bad in ["../x", "a/../b", "/etc/passwd", "sub/x", "", "."] {
            assert!(
                plain_name(Path::new(bad)).is_err(),
                "{:?} must be refused",
                bad
            );
        }
        assert!(
            plain_name(Path::new("../x"))
                .unwrap_err()
                .contains("invalid file name")
        );
    }

    #[test]
    fn check_files_refuses_six_files() {
        let dir = temp_dir("six");
        let mut paths = Vec::new();
        for i in 0..6 {
            let p = dir.join(format!("f{}.txt", i));
            write_file(&p, b"x");
            paths.push(p);
        }
        let err = check_files(&paths).unwrap_err();
        assert!(err.contains("at most 5 files"), "got: {}", err);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_files_refuses_large_file() {
        let dir = temp_dir("large");
        let p = dir.join("big.bin");
        let f = fs::File::create(&p).unwrap();
        f.set_len(MAX_FILE_BYTES + 1).unwrap();
        drop(f);
        let err = check_files(&[p]).unwrap_err();
        assert!(err.contains("big.bin is larger than 25 MB"), "got: {}", err);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_files_keeps_local_paths_and_plain_names() {
        let dir = temp_dir("ok");
        let nested = dir.join("sub").join("patch.diff");
        write_file(&nested, b"hello");
        let small = dir.join("notes.txt");
        write_file(&small, b"12345");
        let files = check_files(&[nested.clone(), small.clone()]).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, nested);
        assert_eq!(files[0].name, "patch.diff");
        assert_eq!(files[0].size, 5);
        assert_eq!(files[1].name, "notes.txt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn check_files_refuses_missing_and_directories() {
        let dir = temp_dir("bad");
        let missing = dir.join("nope.txt");
        let err = check_files(&[missing]).unwrap_err();
        assert!(err.contains("file not found"), "got: {}", err);
        let sub = dir.join("folder");
        fs::create_dir_all(&sub).unwrap();
        let err = check_files(&[sub]).unwrap_err();
        assert!(err.contains("not a file"), "got: {}", err);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn inbox_paths_stay_inside_message_folder() {
        let home = Path::new("/home/u/.config/buffdeck");
        assert_eq!(
            inbox_dir(home, "m-1_a.b").unwrap(),
            home.join("inbox").join("m-1_a.b")
        );
        for bad in ["", ".", "..", "../x", "a/b", "a b", "x\0y"] {
            assert!(inbox_dir(home, bad).is_err(), "id {:?} must fail", bad);
        }
        assert_eq!(
            inbox_path(home, "m1", "diff.patch").unwrap(),
            home.join("inbox").join("m1").join("diff.patch")
        );
        for bad in ["../x", "/etc/passwd", "a/b", "..", ""] {
            assert!(
                inbox_path(home, "m1", bad).is_err(),
                "name {:?} must fail",
                bad
            );
        }
    }

    #[test]
    fn human_size_formats() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1229), "1.2 KB");
        assert_eq!(human_size(25 * 1024 * 1024), "25.0 MB");
        assert_eq!(human_size(1024 * 1024 * 1024), "1.0 GB");
    }

    #[test]
    fn prompt_suffix_and_copy_paths() {
        let inbox = Path::new("/home/u/.config/buffdeck/inbox/m1");
        let files = vec![
            FileRef {
                path: PathBuf::from("/tmp/patch.diff"),
                name: "patch.diff".into(),
                size: 1229,
            },
            FileRef {
                path: PathBuf::from("/tmp/log.txt"),
                name: "log.txt".into(),
                size: 512,
            },
        ];
        let suffix = prompt_suffix(&files, inbox);
        let p1 = inbox.join("patch.diff");
        let p2 = inbox.join("log.txt");
        assert_eq!(
            suffix,
            format!(
                "\n\nAttached files:\n- {} (1.2 KB)\n- {} (512 B)",
                p1.display(),
                p2.display()
            )
        );
        assert_eq!(prompt_suffix(&[], inbox), "");
        assert_eq!(
            copy_path_text(&files, inbox),
            format!("{}\n{}", p1.display(), p2.display())
        );
        assert_eq!(copy_path_text(&[], inbox), "");
    }

    #[test]
    fn cleanup_expired_removes_only_old_folders() {
        let dir = temp_dir("cleanup");
        let inbox = dir.join("inbox");
        let old = inbox.join("old-msg");
        fs::create_dir_all(&old).unwrap();
        write_file(&old.join("a.txt"), b"x");
        write_file(&inbox.join("top.txt"), b"keep me");
        fs::create_dir_all(inbox.join("nested").join("deeper")).unwrap();
        let now = system_now_ms();
        // Far in the future: everything under inbox is older than 7 days.
        let removed = cleanup_expired(&inbox, now + MAX_AGE_MS + 60_000, MAX_AGE_MS);
        assert_eq!(removed, vec![inbox.join("nested"), old.clone()]);
        assert!(!old.exists());
        assert!(inbox.join("top.txt").exists(), "top-level file stays");
        // Fresh folder with max_age 0 (uses MAX_AGE_MS): kept.
        let fresh = inbox.join("fresh");
        fs::create_dir_all(&fresh).unwrap();
        let removed = cleanup_expired(&inbox, system_now_ms(), 0);
        assert!(removed.is_empty(), "fresh folder stays: {:?}", removed);
        // With a now far in the future it is removed even with max_age 0.
        let removed = cleanup_expired(&inbox, system_now_ms() + MAX_AGE_MS + 60_000, 0);
        assert_eq!(removed, vec![fresh.clone()]);
        assert!(!fresh.exists());
        // Missing inbox root is fine.
        assert!(cleanup_expired(&dir.join("missing"), 0, 0).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_message_removes_one_folder() {
        let dir = temp_dir("cleanup-one");
        let inbox = dir.join("inbox");
        let msg = inbox.join("m1");
        fs::create_dir_all(&msg).unwrap();
        write_file(&msg.join("a.txt"), b"x");
        assert!(cleanup_message(&inbox, "m1").unwrap());
        assert!(!msg.exists());
        assert!(!cleanup_message(&inbox, "m1").unwrap());
        assert!(cleanup_message(&inbox, "../x").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
