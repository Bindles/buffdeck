//! Build reports: Markdown rendering, saved-report history and cache.

use super::*;
use crate::autopilot::{self, Task};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Most characters kept in a saved build report.
pub const MAX_REPORT_CHARS: usize = 12_000;

fn fmt_stamp(ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| ms.to_string())
}

/// Most saved report files scanned for the older-than-24h board history.
pub const MAX_REPORT_HISTORY_FILES: usize = 200;
/// Bytes read from the head of one saved report for its summary fields.
const REPORT_HEAD_BYTES: u64 = 8192;

/// One older finished build shown from its saved report file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportSummary {
    pub id: String,
    pub title: String,
    pub project: String,
    pub status: String,
    pub updated_at: i64,
    pub report: String,
}

impl ReportSummary {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "title": self.title,
            "project": self.project,
            "status": self.status,
            "updated_at": self.updated_at,
            "report": self.report,
        })
    }
}

#[derive(Clone, Debug, Default)]
struct ReportHead {
    id: String,
    title: String,
    project: String,
    status: String,
    updated_at: i64,
}

pub(super) fn parse_report_stamp(raw: &str) -> Option<i64> {
    chrono::NaiveDateTime::parse_from_str(raw.trim(), "%Y-%m-%d %H:%M UTC")
        .ok()
        .map(|dt| dt.and_utc().timestamp_millis())
}

/// Parse the summary fields from the head of a saved build report.
fn parse_report_head(text: &str) -> ReportHead {
    let mut head = ReportHead::default();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if idx == 0
            && let Some(title) = line.strip_prefix("# Build: ")
        {
            head.title = one_line(title, MAX_BUILD_TITLE);
        }
        if let Some(v) = line.strip_prefix("- **ID:** ") {
            head.id = v.trim().trim_matches('`').trim().chars().take(64).collect();
        } else if let Some(v) = line.strip_prefix("- **Status:** ") {
            head.status = v
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
        } else if let Some(v) = line.strip_prefix("- **Project:** ") {
            head.project = one_line(v, 200);
        } else if let Some(v) = line.strip_prefix("- **Updated:** ") {
            head.updated_at = parse_report_stamp(v).unwrap_or(0);
        }
    }
    head
}

fn read_report_head(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(REPORT_HEAD_BYTES).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn scan_report_dir(dir: &Path) -> Vec<ReportSummary> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("md"))
        })
        .collect();
    files.sort();
    files.truncate(MAX_REPORT_HISTORY_FILES);
    let mut out = Vec::new();
    for path in files {
        let Some(text) = read_report_head(&path) else {
            continue;
        };
        let mut head = parse_report_head(&text);
        let mtime_ms = fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        if head.id.is_empty() {
            head.id = path
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("build")
                .to_string();
        }
        if head.title.is_empty() {
            head.title = head.id.clone();
        }
        if head.updated_at <= 0 {
            head.updated_at = mtime_ms;
        }
        if head.status.is_empty() {
            continue;
        }
        out.push(ReportSummary {
            id: head.id,
            title: head.title,
            project: head.project,
            status: head.status,
            updated_at: head.updated_at,
            report: path.to_string_lossy().to_string(),
        });
    }
    out
}

/// Cheap directory fingerprint: every report file name with its length and
/// mtime, sorted. The directory mtime alone is not enough: NTFS updates it
/// lazily, so a report written just before the check could keep a stale cache.
/// File metadata is current as soon as the write or rename closes.
type ReportDirKey = Vec<(String, u64, Option<std::time::SystemTime>)>;

struct ReportDirCache {
    dir: PathBuf,
    key: ReportDirKey,
    entries: Vec<ReportSummary>,
}

static REPORT_DIR_CACHE: Mutex<Option<ReportDirCache>> = Mutex::new(None);

fn report_dir_key(dir: &Path) -> Option<ReportDirKey> {
    let rd = fs::read_dir(dir).ok()?;
    let mut key = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name();
        let is_md = std::path::Path::new(&name)
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("md"));
        if !is_md {
            continue;
        }
        let meta = entry.metadata().ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        key.push((name.to_string_lossy().into_owned(), len, mtime));
    }
    key.sort();
    Some(key)
}

/// Parsed reports for one directory, cached until a report file changes
/// (name, length or mtime); no report body is read while the key matches.
fn reports_in_dir(dir: &Path) -> Vec<ReportSummary> {
    let Some(key) = report_dir_key(dir) else {
        return Vec::new();
    };
    {
        let guard = REPORT_DIR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cache) = guard.as_ref()
            && cache.dir == dir
            && cache.key == key
        {
            return cache.entries.clone();
        }
    }
    let entries = scan_report_dir(dir);
    let mut guard = REPORT_DIR_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(ReportDirCache {
        dir: dir.to_path_buf(),
        key,
        entries: entries.clone(),
    });
    entries
}

/// Finished builds older than `older_than_ms` from saved reports in `dir`,
/// newest first and capped at `limit`.
pub fn history_from_reports(
    dir: &Path,
    now: i64,
    older_than_ms: i64,
    limit: usize,
) -> Vec<ReportSummary> {
    let mut out: Vec<ReportSummary> = reports_in_dir(dir)
        .into_iter()
        .filter(|r| matches!(r.status.as_str(), "done" | "failed" | "cancelled"))
        .filter(|r| r.updated_at > 0 && now.saturating_sub(r.updated_at) > older_than_ms)
        .collect();
    out.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    out.truncate(limit);
    out
}

/// Older finished builds from `<buffdeck_home>/builds` (AM-B4 history).
pub fn report_history(now: i64, older_than_ms: i64, limit: usize) -> Vec<ReportSummary> {
    history_from_reports(
        &crate::config::buffdeck_home().join("builds"),
        now,
        older_than_ms,
        limit,
    )
}

/// Markdown report path under `<buffdeck_home>/builds/<id>.md`.
pub fn report_path(id: &str) -> PathBuf {
    let safe: String = clean_id(id)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let name = if safe.is_empty() {
        "build".to_string()
    } else {
        safe
    };
    crate::config::buffdeck_home()
        .join("builds")
        .join(format!("{}.md", name))
}

/// Render a build and its tasks as a Markdown report (redacted and capped).
pub fn report_markdown(b: &Build, all_tasks: &[Task]) -> String {
    let mut tasks: Vec<&Task> = all_tasks.iter().filter(|t| t.build_id == b.id).collect();
    tasks.sort_by(|a, c| a.created_at.cmp(&c.created_at).then(a.id.cmp(&c.id)));
    let pr = progress(b, all_tasks);
    let mut s = String::new();
    s.push_str(&format!(
        "# Build: {}\n\n",
        one_line(&b.title, MAX_BUILD_TITLE)
    ));
    s.push_str(&format!("- **ID:** `{}`\n", b.id));
    s.push_str(&format!("- **Status:** {} ({})\n", b.status, b.phase));
    s.push_str(&format!(
        "- **Round:** {}/{}\n",
        b.round.max(1),
        b.max_rounds
    ));
    if !b.project.trim().is_empty() {
        s.push_str(&format!("- **Project:** {}\n", one_line(&b.project, 200)));
    }
    s.push_str(&format!("- **Folder:** `{}`\n", b.folder));
    if !b.verify.trim().is_empty() {
        s.push_str(&format!("- **Verify:** `{}`\n", b.verify));
    }
    if !b.source.trim().is_empty() {
        s.push_str(&format!("- **Source:** `{}`\n", b.source));
    }
    if !b.from.trim().is_empty() {
        s.push_str(&format!("- **From:** {}\n", one_line(&b.from, 80)));
    }
    s.push_str(&format!(
        "- **Created:** {}\n- **Updated:** {}\n",
        fmt_stamp(b.created_at),
        fmt_stamp(b.updated_at)
    ));
    if !b.review {
        s.push_str("- **Review:** off\n");
    }
    let result_line = if b.result.trim().is_empty() {
        "—".to_string()
    } else {
        one_line(&b.result, 400)
    };
    s.push_str(&format!(
        "- **Result:** {}\n\n## Goal\n\n{}\n\n## Progress\n\n{}/{} done · {} in hand · {} verifying · {} waiting · {} failed\n\n",
        result_line,
        b.goal.trim(),
        pr.done,
        pr.total,
        pr.claimed,
        pr.verifying,
        pr.pending,
        pr.failed
    ));
    s.push_str("## Tasks\n\n");
    if tasks.is_empty() {
        s.push_str("No tasks yet.\n");
    } else {
        s.push_str("| Task | Stage | Status | Tries | Verify | Result |\n");
        s.push_str("| --- | --- | --- | ---: | --- | --- |\n");
        for t in &tasks {
            let stage = if t.stage.trim().is_empty() {
                "build"
            } else {
                t.stage.trim()
            };
            let verify = if t.verify.trim().is_empty() {
                "—".to_string()
            } else if t.check_state.trim().is_empty() {
                "set".to_string()
            } else {
                t.check_state.clone()
            };
            let cell =
                |raw: &str, max: usize| one_line(raw, max).replace('|', "/").replace('\n', " ");
            s.push_str(&format!(
                "| `{}` {} | {} | {} | {} | {} | {} |\n",
                t.id,
                cell(&t.title, 60),
                cell(stage, 20),
                t.status,
                t.tries,
                verify,
                if t.result.trim().is_empty() {
                    "—".to_string()
                } else {
                    cell(&t.result, 120)
                }
            ));
        }
    }
    s.push_str("\n## Verify and review evidence\n\n");
    for t in &tasks {
        let stage = if t.stage.trim().is_empty() {
            "build"
        } else {
            t.stage.trim()
        };
        s.push_str(&format!(
            "### `{}` — {} ({})\n\n",
            t.id,
            one_line(&t.title, 120),
            stage
        ));
        s.push_str(&format!(
            "- Status: {} · tries {} · account {}\n",
            t.status,
            t.tries,
            if t.account.trim().is_empty() {
                "—"
            } else {
                t.account.as_str()
            }
        ));
        if !t.result.trim().is_empty() {
            s.push_str(&format!("- Result: {}\n", one_line(&t.result, 400)));
        }
        if !t.check_state.trim().is_empty() {
            s.push_str(&format!(
                "- Verify: {} — {}\n",
                t.check_state,
                if t.check.trim().is_empty() {
                    "(no output)"
                } else {
                    t.check.as_str()
                }
            ));
        }
        if !t.checks.is_empty() {
            s.push_str("- Check runs:\n");
            for run in &t.checks {
                s.push_str(&format!(
                    "  - {} — {} — {}\n",
                    fmt_stamp(run.at),
                    if run.ok { "passed" } else { "failed" },
                    one_line(&run.output, 300)
                ));
            }
        }
        s.push('\n');
    }
    let redacted = crate::control::redact_secrets(&s);
    truncate_report_chars(&redacted, MAX_REPORT_CHARS)
}

/// Report markdown for one build.
pub fn report_for(id: &str) -> Result<String, String> {
    let b = get(id).ok_or_else(|| "build not found".to_string())?;
    let all = autopilot::list(None, None);
    Ok(report_markdown(&b, &all))
}

/// Write `<buffdeck_home>/builds/<id>.md` (0600) and return its path.
pub fn write_report_for(id: &str) -> Result<PathBuf, String> {
    let b = get(id).ok_or_else(|| "build not found".to_string())?;
    let all = autopilot::list(None, None);
    let md = report_markdown(&b, &all);
    let path = report_path(&b.id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    static REPORT_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = REPORT_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("md.tmp.{}.{}", std::process::id(), seq));
    fs::write(&tmp, md.as_bytes()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    Ok(path)
}

/// Cap report text while keeping its head (title, task list) and tail
/// (verify and review evidence), with a marker in the middle.
pub(super) fn truncate_report_chars(s: &str, max: usize) -> String {
    let total = s.chars().count();
    if total <= max {
        return s.to_string();
    }
    let marker = "\n\n… report truncated; saved copy keeps head and tail …\n\n";
    let marker_len = marker.chars().count();
    if max <= marker_len + 200 {
        return crate::control::truncate_chars(s, max);
    }
    let budget = max - marker_len;
    let head_len = budget * 3 / 5;
    let tail_len = budget - head_len;
    let head: String = s.chars().take(head_len).collect();
    let tail: String = s.chars().skip(total - tail_len).collect();
    format!("{head}{marker}{tail}")
}
