//! Git status and diff helpers.

use super::files::read_preview;
use super::run::{Capture, kill_child_tree, read_capped};
use super::types::{
    CODE_GIT_TIMEOUT_MS, CODE_MAX_DIFF_BYTES, CODE_MAX_GIT_OUTPUT_BYTES, CODE_MAX_OUTPUT_BYTES,
    CODE_MAX_STATUS_FILES, GitDiff, GitFile, GitStatus,
};
use super::util::{canon_clean, utf8_prefix, validate_rel};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub(super) struct GitCtx {
    pub(super) top: PathBuf,
    pub(super) prefix: String,
}

impl GitCtx {
    fn repo_rel(&self, workspace_rel: &str) -> String {
        if self.prefix.is_empty() {
            workspace_rel.to_string()
        } else {
            format!("{}/{}", self.prefix, workspace_rel)
        }
    }

    fn workspace_rel(&self, repo_rel: &str) -> Option<String> {
        if self.prefix.is_empty() {
            return Some(repo_rel.to_string());
        }
        let prefix = format!("{}/", self.prefix);
        repo_rel.strip_prefix(&prefix).map(str::to_string)
    }
}

fn git_ctx(root: &Path) -> Result<GitCtx, String> {
    let top = git_out(root, &["rev-parse", "--show-toplevel"])?;
    let top_path = PathBuf::from(top.trim());
    let top_canon =
        canon_clean(&top_path).unwrap_or_else(|| crate::platform::strip_win_prefix(top_path));
    let root_canon =
        canon_clean(root).unwrap_or_else(|| crate::platform::strip_win_prefix(root.to_path_buf()));
    let prefix = root_canon
        .strip_prefix(&top_canon)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    Ok(GitCtx {
        top: top_canon,
        prefix: prefix.trim_matches('/').to_string(),
    })
}

fn branch_from_header(rest: &str) -> String {
    let rest = rest.trim();
    if let Some(b) = rest.strip_prefix("No commits yet on ") {
        b.trim().to_string()
    } else if let Some(b) = rest.strip_prefix("Initial commit on ") {
        b.trim().to_string()
    } else if rest.starts_with("HEAD (no branch)") {
        "HEAD".into()
    } else {
        rest.split("...")
            .next()
            .unwrap_or(rest)
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string()
    }
}

/// Read git branch and working-tree changes for `root`.
pub fn git_status(root: &Path) -> GitStatus {
    let ctx = match git_ctx(root) {
        Ok(c) => c,
        Err(e) => {
            return GitStatus {
                is_git: false,
                error: e,
                ..GitStatus::default()
            };
        }
    };
    match git_out(
        &ctx.top,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "-b",
            "--untracked-files=all",
        ],
    ) {
        Ok(text) => parse_status(&text, &ctx),
        Err(e) => GitStatus {
            is_git: false,
            error: e,
            ..GitStatus::default()
        },
    }
}

pub(super) fn parse_status(text: &str, ctx: &GitCtx) -> GitStatus {
    let mut st = GitStatus {
        is_git: true,
        ..GitStatus::default()
    };
    let tokens: Vec<&str> = text.split('\0').collect();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i].trim_end_matches('\r');
        i += 1;
        if token.is_empty() {
            continue;
        }
        if let Some(rest) = token.strip_prefix("## ") {
            st.branch = branch_from_header(rest);
            continue;
        }
        if token.len() < 4 || token.as_bytes().get(2) != Some(&b' ') {
            continue;
        }
        let code = token[..2].to_string();
        let path = token[3..].to_string();
        // With -z, a rename or copy is followed by one extra NUL field that
        // holds the original path. Consume it so it cannot look like a status.
        let first = code.chars().next().unwrap_or(' ');
        if (first == 'R' || first == 'C') && i < tokens.len() {
            i += 1;
        }
        let Some(workspace_path) = ctx.workspace_rel(&path) else {
            continue;
        };
        if workspace_path.is_empty() {
            continue;
        }
        if st.files.len() >= CODE_MAX_STATUS_FILES {
            st.truncated = true;
            break;
        }
        st.files.push(GitFile {
            path: workspace_path,
            code,
        });
    }
    st
}

/// Read the diff for one file (`rel`) from HEAD, including untracked files.
pub fn git_diff(root: &Path, rel: &str) -> GitDiff {
    let mut out = GitDiff {
        path: rel.trim().to_string(),
        ..GitDiff::default()
    };
    let clean = match validate_rel(rel) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };
    let ctx = match git_ctx(root) {
        Ok(c) => c,
        Err(e) => {
            out.error = e;
            return out;
        }
    };
    let repo_rel = ctx.repo_rel(&clean);
    let tracked = git_out(&ctx.top, &["ls-files", "--error-unmatch", "--", &repo_rel]).is_ok();
    if !tracked {
        let preview = read_preview(root, &clean);
        if !preview.error.is_empty() {
            out.error = preview.error;
            return out;
        }
        let mut text = String::new();
        for line in preview.text.lines() {
            text.push('+');
            text.push_str(line);
            text.push('\n');
        }
        out.added = text.lines().count();
        let (cut, truncated) = utf8_prefix(text.as_bytes(), CODE_MAX_DIFF_BYTES);
        out.text = cut;
        out.truncated = preview.truncated || truncated;
        return out;
    }
    // HEAD shows staged and unstaged edits together. An unborn branch has no
    // HEAD, so fall back to the staged diff and then the unstaged diff.
    let full = match git_out(&ctx.top, &["diff", "--no-color", "HEAD", "--", &repo_rel]) {
        Ok(t) => t,
        Err(_) => {
            let staged = git_out(
                &ctx.top,
                &["diff", "--cached", "--no-color", "--", &repo_rel],
            )
            .unwrap_or_default();
            if staged.trim().is_empty() {
                git_out(&ctx.top, &["diff", "--no-color", "--", &repo_rel]).unwrap_or_default()
            } else {
                staged
            }
        }
    };
    for line in full.lines() {
        if line.starts_with("+++ ") || line.starts_with("--- ") {
            continue;
        }
        if line.starts_with('+') {
            out.added += 1;
        } else if line.starts_with('-') {
            out.removed += 1;
        }
    }
    let (cut, truncated) = utf8_prefix(full.as_bytes(), CODE_MAX_DIFF_BYTES);
    out.text = cut;
    out.truncated = truncated;
    out
}

fn git_error_message(stderr: &str, args: &[&str]) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let pick = lines
        .iter()
        .rev()
        .find(|l| l.starts_with("fatal:") || l.starts_with("error:"))
        .or_else(|| lines.last());
    match pick {
        Some(line) => line
            .trim_start_matches("fatal:")
            .trim_start_matches("error:")
            .trim()
            .to_string(),
        None => format!("git {} failed", args.first().copied().unwrap_or("")),
    }
}

pub(super) fn git_out(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    unsafe {
        use std::os::unix::process::CommandExt;
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("git is not available: {}", e))?;
    let stdout_cap = Arc::new(Capture::default());
    let stderr_cap = Arc::new(Capture::default());
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        let cap = Arc::clone(&stdout_cap);
        readers.push(thread::spawn(move || {
            read_capped(out, cap, CODE_MAX_GIT_OUTPUT_BYTES)
        }));
    }
    if let Some(err) = child.stderr.take() {
        let cap = Arc::clone(&stderr_cap);
        readers.push(thread::spawn(move || {
            read_capped(err, cap, CODE_MAX_OUTPUT_BYTES)
        }));
    }
    let timeout = Duration::from_millis(CODE_GIT_TIMEOUT_MS);
    let started = Instant::now();
    let mut status = None;
    let mut timed_out = false;
    let mut wait_error = String::new();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                status = Some(s);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_child_tree(&mut child);
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                wait_error = format!("wait failed: {}", e);
                kill_child_tree(&mut child);
                let _ = child.wait();
                break;
            }
        }
    }
    for r in readers {
        let _ = r.join();
    }
    if timed_out {
        return Err(format!(
            "git {} timed out after {} ms",
            args.first().copied().unwrap_or(""),
            timeout.as_millis()
        ));
    }
    if !wait_error.is_empty() {
        return Err(wait_error);
    }
    let stderr = {
        let st = stderr_cap.inner.lock().unwrap_or_else(|e| e.into_inner());
        String::from_utf8_lossy(&st.buf).into_owned()
    };
    if let Some(s) = status
        && !s.success()
    {
        return Err(git_error_message(&stderr, args));
    }
    let stdout = {
        let st = stdout_cap.inner.lock().unwrap_or_else(|e| e.into_inner());
        st.buf.clone()
    };
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}
