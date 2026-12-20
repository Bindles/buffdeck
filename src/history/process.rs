//! External CLI detection: log owner pids, Windows/Unix cmdline
//! matching, and stop helpers.

use super::*;

/// Latest CLI process id written in the chat log (tail for continued chats).
pub(super) fn log_owner_pid(path: &Path) -> Option<u32> {
    use std::io::{Read, Seek, SeekFrom};
    #[derive(Deserialize, Default)]
    struct LogPidLine {
        pid: Option<u32>,
    }
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(65536);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; (len - start) as usize];
    f.read_exact(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<&str> = text.split('\n').collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    lines
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .find_map(|l| {
            serde_json::from_str::<LogPidLine>(l)
                .ok()
                .and_then(|x| x.pid)
        })
}

#[cfg(not(windows))]
pub(super) fn arg_is_cli_name(arg: &[u8]) -> bool {
    let s = String::from_utf8_lossy(arg).to_ascii_lowercase();
    let base = s.rsplit('/').next().unwrap_or(&s);
    base.contains("freebuff") || base.contains("codebuff")
}

/// True when `/proc/<pid>/cmdline` looks like a Freebuff/Codebuff CLI: the
/// program name (argv[0]) or, for an interpreter launch like
/// `node /path/freebuff`, the script argument (argv[1]). Arguments after that
/// (prompts, file names) never count, so a reused pid cannot be mistaken for
/// the CLI just because it mentions "freebuff".
#[cfg(not(windows))]
pub(super) fn pid_is_freebuff_cli(pid: u32) -> bool {
    let Ok(cmd) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return false;
    };
    let parts: Vec<&[u8]> = cmd.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
    let Some(first) = parts.first() else {
        return false;
    };
    arg_is_cli_name(first) || parts.get(1).is_some_and(|arg| arg_is_cli_name(arg))
}

/// Lowercased file name of a Windows path (splits on both `\` and `/`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_basename_lower(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .to_ascii_lowercase()
}

/// True when a Windows image path/name is the Freebuff/Codebuff CLI itself.
/// `node.exe` and `cmd.exe` are interpreters and are not matched here; see
/// [`win_cmdline_is_cli`]. `buffdeck.exe` never matches.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_image_is_cli(image: &str) -> bool {
    matches!(
        win_basename_lower(image).as_str(),
        "freebuff.exe" | "freebuff" | "codebuff.exe" | "codebuff"
    )
}

/// True when one Windows command-line argument names the CLI: its base name
/// contains freebuff/codebuff, or it is a path with a `freebuff`/`codebuff`
/// directory component (for example `node ...\freebuff\bin.js`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn win_arg_is_cli_name(arg: &str) -> bool {
    let lower = arg.trim().trim_matches('"').to_ascii_lowercase();
    let base = win_basename_lower(&lower);
    if base.contains("freebuff") || base.contains("codebuff") {
        return true;
    }
    lower.contains("\\freebuff\\")
        || lower.contains("/freebuff/")
        || lower.contains("\\codebuff\\")
        || lower.contains("/codebuff/")
}

/// Split a Windows command line into arguments (double quotes group, `\"`
/// escapes a quote inside quotes). Enough for process command lines.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn split_windows_args(cmdline: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_arg = false;
    let mut chars = cmdline.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_arg = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_arg {
                    out.push(std::mem::take(&mut cur));
                    has_arg = false;
                }
            }
            c => {
                cur.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        out.push(cur);
    }
    out
}

/// True when a Windows process command line is a Freebuff/Codebuff CLI: the
/// image is `freebuff.exe`, or an interpreter (`node`, `bun`, `cmd /c`) runs a
/// freebuff/codebuff script or shim as its first argument. Later arguments
/// never count, and `buffdeck.exe` never matches.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn win_cmdline_is_cli(cmdline: &str) -> bool {
    let args = split_windows_args(cmdline);
    let Some(first) = args.first() else {
        return false;
    };
    let base = win_basename_lower(first);
    if base == "buffdeck.exe" || base == "buffdeck" {
        return false;
    }
    if win_image_is_cli(first) {
        return true;
    }
    match base.as_str() {
        "node.exe" | "node" | "bun.exe" | "bun" | "npx.exe" | "npx" => {
            args.get(1).is_some_and(|a| win_arg_is_cli_name(a))
        }
        "cmd.exe" | "cmd" => {
            let mut it = args.iter().skip(1).filter(|a| {
                let l = a.to_ascii_lowercase();
                !matches!(l.as_str(), "/c" | "/k" | "/q" | "/d" | "/s")
            });
            it.next().is_some_and(|a| win_arg_is_cli_name(a))
        }
        _ => false,
    }
}

/// Windows: full image path of `pid` through `QueryFullProcessImageNameW`.
#[cfg(windows)]
pub(super) fn win_process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Windows: command line of `pid` from CIM through hidden PowerShell.
/// Results are cached per pid because a process command line does not change
/// and `wait_pid_gone` polls `pid_is_freebuff_cli` every 40 ms.
#[cfg(windows)]
pub(super) fn win_process_cmdline(pid: u32) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<Vec<(u32, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(guard) = cache.lock()
        && let Some((_, cmd)) = guard.iter().find(|(p, _)| *p == pid)
    {
        return Some(cmd.clone());
    }
    let ps = crate::platform::powershell_program()?;
    let script = format!(
        "(Get-CimInstance Win32_Process -Filter 'ProcessId={pid}' -ErrorAction SilentlyContinue).CommandLine"
    );
    let mut child = crate::platform::hidden_command(ps.as_os_str())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(1500);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return None;
    }
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.push((pid, text.clone()));
    }
    Some(text)
}

/// True when `pid` on Windows looks like a Freebuff/Codebuff CLI. The image
/// name settles `freebuff.exe` directly; interpreters (`node.exe`, `cmd.exe`)
/// need their command line from CIM.
#[cfg(windows)]
pub(super) fn pid_is_freebuff_cli(pid: u32) -> bool {
    if pid <= 1 {
        return false;
    }
    let Some(image) = win_process_image(pid) else {
        return false;
    };
    if win_image_is_cli(&image) {
        return true;
    }
    let base = win_basename_lower(&image);
    if matches!(
        base.as_str(),
        "node.exe" | "bun.exe" | "npx.exe" | "cmd.exe"
    ) {
        return win_process_cmdline(pid).is_some_and(|c| win_cmdline_is_cli(&c));
    }
    false
}

/// Process id of another running Freebuff CLI that still owns this chat's log
/// (for example a chat started in a separate terminal), or `None`. `own_pids`
/// are the CLI processes BuffDeck started itself.
pub fn chat_external_pid(chat: &ChatSummary, own_pids: &[u32]) -> Option<u32> {
    if chat.is_desktop() {
        return None;
    }
    let pid = log_owner_pid(&chat.dir.join("log.jsonl"))?;
    if pid <= 1 || pid == std::process::id() || own_pids.contains(&pid) {
        return None;
    }
    pid_is_freebuff_cli(pid).then_some(pid)
}

/// True when another running Freebuff CLI process still owns this chat's log.
/// Import can take over such a chat by stopping that process first.
pub fn chat_externally_live(chat: &ChatSummary, own_pids: &[u32]) -> bool {
    chat_external_pid(chat, own_pids).is_some()
}

pub(super) fn wait_pid_gone(pid: u32, timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    loop {
        if !pid_is_freebuff_cli(pid) {
            return true;
        }
        if start.elapsed() >= std::time::Duration::from_millis(timeout_ms) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// Stop another Freebuff CLI process that owns a chat so BuffDeck can resume
/// that chat with `--continue`. Sends SIGTERM, waits up to 1.2 s, then SIGKILL,
/// waits up to 0.8 s. Only signals while `/proc/<pid>` still looks like a
/// Freebuff CLI (guards against pid reuse). Returns true when it is gone.
pub fn stop_external_cli(pid: u32) -> bool {
    if pid <= 1 || pid == std::process::id() || !pid_is_freebuff_cli(pid) {
        return false;
    }
    crate::platform::terminate_pid(pid);
    if wait_pid_gone(pid, 1_200) {
        return true;
    }
    if pid_is_freebuff_cli(pid) {
        crate::platform::kill_pid(pid);
    }
    wait_pid_gone(pid, 800)
}

/// True when the chat log belongs to process `pid`. The CLI writes its pid in every
/// log line: a new chat has it in the first line, a continued chat has it in the last
/// lines (older lines keep the previous process id).
pub(crate) fn log_has_pid(path: &Path, pid: u32) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    #[derive(Deserialize, Default)]
    struct LogPidLine {
        pid: Option<u32>,
    }
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let line_pid = |line: &str| -> Option<u32> {
        serde_json::from_str::<LogPidLine>(line)
            .ok()
            .and_then(|l| l.pid)
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut head = vec![0u8; len.min(8192) as usize];
    let _ = f.read_exact(&mut head);
    let head_text = String::from_utf8_lossy(&head);
    if head_text
        .split('\n')
        .next()
        .map(|l| line_pid(l) == Some(pid))
        .unwrap_or(false)
    {
        return true;
    }
    if len <= 8192 {
        // Small log: check every line. A continued chat keeps the old run's
        // lines (old pid) and only appends new lines with the new pid.
        return head_text
            .split('\n')
            .filter(|l| !l.trim().is_empty())
            .any(|l| line_pid(l) == Some(pid));
    }
    let tail_len = len.min(65536);
    if f.seek(SeekFrom::Start(len - tail_len)).is_err() {
        return false;
    }
    let mut tail = vec![0u8; tail_len as usize];
    if f.read_exact(&mut tail).is_err() {
        return false;
    }
    let tail_text = String::from_utf8_lossy(&tail);
    let mut lines: Vec<&str> = tail_text.split('\n').collect();
    if len > tail_len {
        // The first line of the tail starts in the middle of a line.
        lines.remove(0);
    }
    lines
        .iter()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(3)
        .any(|l| line_pid(l) == Some(pid))
}

/// Most recently updated chat of a profile updated at or after `since_ms`.
/// Kept as a simple one-shot API for tests and tools; the app uses the cached
/// `scan::ChatCache::live_chat` through the background scan worker.
#[allow(dead_code)]
pub fn latest_chat_since(profile: &Profile, since_ms: i64) -> Option<ChatSummary> {
    crate::scan::ChatCache::new().live_chat(profile, None, since_ms)
}

/// Chat of a profile that belongs to the live CLI process `pid`.
/// The CLI writes its pid in every log line, so a session that shares a config dir
/// with other CLI windows (slot 0 uses ~/.config/manicode) still finds its own chat.
#[allow(dead_code)]
pub fn chat_for_pid(profile: &Profile, pid: u32, since_ms: i64) -> Option<ChatSummary> {
    crate::scan::ChatCache::new().live_chat(profile, Some(pid), since_ms)
}
