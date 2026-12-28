//! ProjMap app helpers: binary discovery, running-process detection, window
//! focus on Windows and launching the app.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ------------------------------------------------------------------ ProjMap app

#[cfg(unix)]
pub(super) fn is_exec_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
pub(super) fn is_exec_file(path: &Path) -> bool {
    path.is_file()
}

/// File name of the ProjMap binary on this platform.
fn projmap_exe_name() -> &'static str {
    if cfg!(windows) {
        "projmap.exe"
    } else {
        "projmap"
    }
}

/// Hide the console window of a helper command on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Fallback ProjMap locations: next to the BuffDeck binary (Windows), then the
/// usual checkout build paths under the home profile.
fn projmap_fallback_paths(home: &Path, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let exe = projmap_exe_name();
    let mut out = Vec::new();
    #[cfg(windows)]
    if let Some(dir) = exe_dir {
        out.push(dir.join(exe));
        // Walk up a few folders so a dev checkout works: the BuffDeck binary in
        // `<repo>/target/debug` finds `<repo>/projmap-win/target/debug/projmap.exe`.
        let mut cur = Some(dir);
        let mut bases: Vec<PathBuf> = Vec::new();
        for _ in 0..4 {
            let Some(d) = cur else { break };
            bases.push(d.to_path_buf());
            cur = d.parent();
        }
        for base in bases {
            for name in ["projmap-win", "projmap"] {
                for profile in ["release", "debug"] {
                    out.push(base.join(name).join("target").join(profile).join(exe));
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = exe_dir;
    for name in ["projmap", "projmap-win"] {
        for profile in ["release", "debug"] {
            out.push(
                home.join("Projects")
                    .join(name)
                    .join("target")
                    .join(profile)
                    .join(exe),
            );
        }
    }
    out
}

pub(super) fn projmap_bin_in_dirs(
    env: Option<&str>,
    home: &Path,
    path_var: Option<&str>,
    exe_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(v) = env.map(str::trim).filter(|v| !v.is_empty()) {
        let p = PathBuf::from(v);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(path) = path_var {
        for dir in std::env::split_paths(path) {
            let p = dir.join(projmap_exe_name());
            if is_exec_file(&p) {
                return Some(p);
            }
        }
    }
    projmap_fallback_paths(home, exe_dir)
        .into_iter()
        .find(|p| is_exec_file(p))
}

/// Find the ProjMap binary: `BUFFDECK_PROJMAP_BIN` / `PROJMAP_BIN`, then PATH,
/// then a binary next to BuffDeck (Windows) and the usual checkout build paths
/// under `<home>/Projects/projmap{,-win}`.
#[allow(dead_code)]
pub fn projmap_bin_in(env: Option<&str>, home: &Path, path_var: Option<&str>) -> Option<PathBuf> {
    projmap_bin_in_dirs(env, home, path_var, None)
}

/// Choose the env override: `BUFFDECK_PROJMAP_BIN` then `PROJMAP_BIN`;
/// blank values are ignored so the next lookup step can run.
pub(super) fn projmap_env_override<'a>(
    primary: Option<&'a str>,
    secondary: Option<&'a str>,
) -> Option<&'a str> {
    primary
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| secondary.map(str::trim).filter(|v| !v.is_empty()))
}

pub fn projmap_bin() -> Option<PathBuf> {
    let primary = std::env::var("BUFFDECK_PROJMAP_BIN").ok();
    let secondary = std::env::var("PROJMAP_BIN").ok();
    let env = projmap_env_override(primary.as_deref(), secondary.as_deref());
    let home = crate::config::home_dir();
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let path_var = std::env::var("PATH").ok();
    projmap_bin_in_dirs(env, &home, path_var.as_deref(), exe_dir.as_deref())
}

/// Parse `tasklist /FI "IMAGENAME eq projmap.exe" /FO CSV /NH` output and
/// return the PIDs. Localized ``INFO: No tasks...`` lines are skipped because
/// they have no numeric second CSV field.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_tasklist_csv(text: &str) -> Vec<u32> {
    let mut pids = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.to_ascii_uppercase().starts_with("INFO:") {
            continue;
        }
        let mut fields: Vec<String> = Vec::new();
        let mut cur = String::new();
        let mut in_quotes = false;
        for ch in line.chars() {
            match ch {
                '"' => in_quotes = !in_quotes,
                ',' if !in_quotes => fields.push(std::mem::take(&mut cur)),
                _ => cur.push(ch),
            }
        }
        fields.push(cur);
        if fields.len() >= 2
            && let Ok(pid) = fields[1].trim().parse::<u32>()
        {
            pids.push(pid);
        }
    }
    pids
}

/// PIDs of running ProjMap processes found under `proc_root` (usually `/proc`).
#[cfg_attr(windows, allow(dead_code))]
pub fn projmap_running_pids_in(proc_root: &Path, own_pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(proc_root) else {
        return out;
    };
    for ent in rd.flatten() {
        let Ok(pid) = ent.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == own_pid {
            continue;
        }
        let dir = ent.path();
        let comm = fs::read_to_string(dir.join("comm")).unwrap_or_default();
        let mut matched = comm.trim() == "projmap";
        if !matched && let Ok(raw) = fs::read(dir.join("cmdline")) {
            let first = raw.split(|b| *b == 0).next().unwrap_or(&[]);
            let first = String::from_utf8_lossy(first);
            let fname = Path::new(first.trim())
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            matched = fname == "projmap";
        }
        if matched {
            out.push(pid);
        }
    }
    out.sort_unstable();
    out
}

pub fn projmap_running_pids() -> Vec<u32> {
    let own = std::process::id();
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", "IMAGENAME eq projmap.exe", "/FO", "CSV", "/NH"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        let Ok(out) = cmd.output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut pids: Vec<u32> = parse_tasklist_csv(&text)
            .into_iter()
            .filter(|p| *p != own)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }
    #[cfg(not(windows))]
    {
        let proc_root = std::env::var("BUFFDECK_PROC_ROOT")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/proc"));
        projmap_running_pids_in(&proc_root, own)
    }
}

/// Rank a visible top-level window of a ProjMap process: 0 = exact
/// "ProjMap" title, 1 = title contains "projmap", 2 = any other window.
/// Console windows are skipped: `projmap.exe` is a console-subsystem build, so
/// a console window started for it must not win over the GPUI window.
#[cfg(any(windows, test))]
pub(super) fn projmap_window_rank(title: &str, class: &str) -> Option<u8> {
    if class.eq_ignore_ascii_case("ConsoleWindowClass")
        || class.eq_ignore_ascii_case("PseudoConsoleWindow")
    {
        return None;
    }
    let t = title.trim();
    if t.is_empty() {
        return None;
    }
    if t.eq_ignore_ascii_case("projmap") {
        Some(0)
    } else if t
        .as_bytes()
        .windows(7)
        .any(|w| w.eq_ignore_ascii_case(b"projmap"))
    {
        Some(1)
    } else {
        Some(2)
    }
}

/// PowerShell fallback that asks the shell to activate ProjMap by PID.
/// Exit code 0 = activated, 1 = not activated. Kept for tests only; background
/// open never activates ProjMap.
#[cfg(any(windows, test))]
#[allow(dead_code)]
pub(super) fn ps_focus_script(pid: u32) -> String {
    format!(
        "$s = New-Object -ComObject WScript.Shell; if ($s.AppActivate({pid})) {{ exit 0 }} else {{ exit 1 }}"
    )
}

/// Find the best visible top-level window owned by one of the running ProjMap
/// PIDs. Console windows, untitled windows, and small tool/helper windows are
/// skipped; a minimized main window still counts.
#[cfg(windows)]
fn find_projmap_window(pids: &[u32]) -> Option<isize> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    struct Ctx<'a> {
        pids: &'a [u32],
        best: Option<(u8, isize)>,
    }
    unsafe fn text_of(h: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
    unsafe fn class_of(h: HWND) -> String {
        let mut buf = [0u16; 128];
        let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> i32 {
        let ctx = unsafe { &mut *(l as *mut Ctx<'_>) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        if pid == 0 || !ctx.pids.contains(&pid) || unsafe { IsWindowVisible(h) } == 0 {
            return 1;
        }
        let title = unsafe { text_of(h) };
        let class = unsafe { class_of(h) };
        let Some(rank) = projmap_window_rank(&title, &class) else {
            return 1;
        };
        // Only the other-window fallback needs the size/tool checks: a
        // minimized window reports an off-screen icon rect, so skip it there.
        if rank == 2 && unsafe { IsIconic(h) } == 0 {
            let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            if ex & WS_EX_TOOLWINDOW != 0 {
                return 1;
            }
            let mut r = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if unsafe { GetWindowRect(h, &mut r) } == 0
                || r.right - r.left < 120
                || r.bottom - r.top < 80
            {
                return 1;
            }
        }
        if ctx.best.map(|(r, _)| rank < r).unwrap_or(true) {
            ctx.best = Some((rank, h as isize));
        }
        if rank == 0 { 0 } else { 1 }
    }
    let mut ctx = Ctx { pids, best: None };
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx<'_> as LPARAM) };
    ctx.best.map(|(_, h)| h)
}

/// Show one ProjMap window without activating it (no focus steal).
#[cfg(windows)]
fn activate_projmap_window(raw: isize) -> bool {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
    let h = raw as HWND;
    unsafe {
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    true
}

/// Bring an existing ProjMap window to the front on Windows by matching the
/// running ProjMap PIDs to top-level windows. Waits up to about one second for
/// a window to appear (a just-started ProjMap has a PID before it has a
/// window). Returns false when no window could be brought forward, so the
/// caller can try the PowerShell `AppActivate` fallback.
#[cfg(windows)]
fn focus_projmap_windows(pids: &[u32]) -> bool {
    for attempt in 0..10 {
        if let Some(h) = find_projmap_window(pids) {
            return activate_projmap_window(h);
        }
        if attempt < 9 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    false
}

#[cfg(windows)]
fn focus_projmap_window(pids: &[u32]) -> bool {
    // Background open only: never use AppActivate/SetForegroundWindow here.
    focus_projmap_windows(pids)
}

#[cfg(unix)]
fn focus_projmap_window(_pids: &[u32]) {
    let bin = std::env::var("BUFFDECK_HYPRCTL_BIN").unwrap_or_else(|_| "hyprctl".to_string());
    let _ = Command::new(bin)
        .args(["dispatch", "hl.dsp.focus({ window = \"class:projmap\" })"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(any(unix, windows)))]
fn focus_projmap_window(_pids: &[u32]) {}

fn spawn_projmap(bin: &Path) -> Result<(), String> {
    let home = crate::config::home_dir();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let quote = |s: String| s.replace('\'', "''");
        let script = format!(
            "Start-Process -FilePath '{}' -WorkingDirectory '{}' -WindowStyle Minimized",
            quote(bin.display().to_string()),
            quote(home.display().to_string())
        );
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = cmd
            .status()
            .map_err(|e| format!("Could not open ProjMap ({}): {e}", bin.display()))?;
        if !status.success() {
            return Err(format!("Could not open ProjMap ({})", bin.display()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new(bin);
        cmd.current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.spawn()
            .map(|mut child| {
                // Reap in the background so a closed ProjMap leaves no zombie.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            })
            .map_err(|e| format!("Could not open ProjMap ({}): {e}", bin.display()))
    }
}

/// Open ProjMap, or focus its window when it is already running.
pub fn open_projmap() -> Result<String, String> {
    let pids = projmap_running_pids();
    if !pids.is_empty() {
        #[cfg(windows)]
        {
            if focus_projmap_window(&pids) {
                return Ok("ProjMap is already open.".to_string());
            }
            return Ok(
                "ProjMap is already open, but its window could not be brought to the front."
                    .to_string(),
            );
        }
        #[cfg(not(windows))]
        {
            focus_projmap_window(&pids);
            return Ok("ProjMap is already open.".to_string());
        }
    }
    let Some(bin) = projmap_bin() else {
        return Err(
            "ProjMap was not found. Set BUFFDECK_PROJMAP_BIN (or PROJMAP_BIN) to its binary, or build projmap-win."
                .to_string(),
        );
    };
    spawn_projmap(&bin)?;
    Ok("Opened ProjMap.".to_string())
}
