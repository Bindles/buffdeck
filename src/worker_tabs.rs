//! Worker terminal container: one Windows Terminal window named
//! `buffy-workers` (one tab per live worker), or one tmux session on Linux.
//!
//! Each tab starts in the worker's project folder, is titled with the card id
//! and runs the worker command itself. When the worker exits the tab closes;
//! closing the window kills every worker in it. The window starts minimized
//! and is only brought forward when the user presses FOCUS in the WORKERS card.
#![allow(dead_code)]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Name of the one Windows Terminal window / tmux session.
pub const WINDOW: &str = "buffy-workers";
/// tmux session name on Linux.
pub const SESSION: &str = "buffy-workers";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerTab {
    pub id: String,
    pub card: String,
    pub machine: String,
    pub kind: String,
    pub dir: String,
    pub log: String,
    pub started: String,
    pub stopped: String,
    pub state: String,
    pub pid: Option<u32>,
    pub record: PathBuf,
}

impl WorkerTab {
    /// A local worker running inside a tab (the record carries a real pid).
    pub fn local_running(&self) -> bool {
        self.pid.is_some() && self.state == "running"
    }
}

/// `wt -w buffy-workers new-tab -d <dir> --title <card-id> -- <command>`.
pub fn wt_new_tab_args(window: &str, dir: &str, title: &str, command: &[String]) -> Vec<String> {
    let mut args = vec![
        "-w".to_string(),
        window.to_string(),
        "new-tab".to_string(),
        "-d".to_string(),
        dir.to_string(),
        "--title".to_string(),
        title.to_string(),
        "--".to_string(),
    ];
    args.extend(command.iter().cloned());
    args
}

/// `wt -w buffy-workers focus-tab -t <index>`.
pub fn wt_focus_tab_args(window: &str, index: usize) -> Vec<String> {
    vec![
        "-w".to_string(),
        window.to_string(),
        "focus-tab".to_string(),
        "-t".to_string(),
        index.to_string(),
    ]
}

/// `tmux new-session -d -s buffy-workers -n <card> -c <dir> <command>`.
pub fn tmux_new_session_args(session: &str, dir: &str, title: &str, command: &str) -> Vec<String> {
    vec![
        "new-session".into(),
        "-d".into(),
        "-s".into(),
        session.into(),
        "-n".into(),
        title.into(),
        "-c".into(),
        dir.into(),
        command.into(),
    ]
}

/// `tmux new-window -d -t buffy-workers -n <card> -c <dir> <command>`.
pub fn tmux_new_window_args(session: &str, dir: &str, title: &str, command: &str) -> Vec<String> {
    vec![
        "new-window".into(),
        "-d".into(),
        "-t".into(),
        session.into(),
        "-n".into(),
        title.into(),
        "-c".into(),
        dir.into(),
        command.into(),
    ]
}

/// `tmux select-window -t buffy-workers:<card>`.
pub fn tmux_focus_args(session: &str, title: &str) -> Vec<String> {
    vec![
        "select-window".into(),
        "-t".into(),
        format!("{session}:{title}"),
    ]
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Base64 of a UTF-16LE string for `powershell.exe -EncodedCommand`.
pub fn base64_utf16(text: &str) -> String {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(table[((n >> 18) & 63) as usize] as char);
        out.push(table[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            table[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            table[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Windows tab command: a hidden PowerShell wrapper writes its pid to
/// `<id>.pid`, runs the worker with stdout+stderr in `<id>.log`, then exits
/// so the Windows Terminal tab closes when the worker ends. `taskkill /T`
/// on that pid also kills the worker and lets the tab close.
pub fn windows_worker_command(
    bin: &str,
    argv: &[String],
    log: &Path,
    pid_file: &Path,
) -> Vec<String> {
    let mut script = format!(
        "Set-Content -LiteralPath {} -Value $PID -Encoding ASCII; & {}",
        ps_quote(&pid_file.to_string_lossy()),
        ps_quote(bin)
    );
    for a in argv {
        script.push(' ');
        script.push_str(&ps_quote(a));
    }
    script.push_str(&format!(
        " *> {}; exit $LASTEXITCODE",
        ps_quote(&log.to_string_lossy())
    ));
    vec![
        "powershell.exe".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-EncodedCommand".into(),
        base64_utf16(&script),
    ]
}

/// Linux tab command: `echo $$ > pid; exec <bin> <argv> > log 2>&1`.
pub fn posix_worker_script(bin: &str, argv: &[String], log: &Path, pid_file: &Path) -> String {
    let mut cmd = format!(
        "echo $$ > {}; exec {}",
        sh_quote(&pid_file.to_string_lossy()),
        sh_quote(bin)
    );
    for a in argv {
        cmd.push(' ');
        cmd.push_str(&sh_quote(a));
    }
    cmd.push_str(&format!(" > {} 2>&1", sh_quote(&log.to_string_lossy())));
    cmd
}

/// Command after `--` for `wt new-tab`: Windows uses the PowerShell wrapper,
/// other platforms wrap with `sh -c`.
pub fn worker_tab_command(bin: &str, argv: &[String], log: &Path, pid_file: &Path) -> Vec<String> {
    if cfg!(windows) {
        windows_worker_command(bin, argv, log, pid_file)
    } else {
        vec![
            "sh".into(),
            "-c".into(),
            posix_worker_script(bin, argv, log, pid_file),
        ]
    }
}

fn wt_bin() -> String {
    std::env::var("BUFFDECK_WT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "wt.exe".into())
}

/// True when a tab container can be used here (`wt.exe` on Windows, `tmux` on
/// Linux). `BUFFDECK_WORKER_TABS=off` forces the direct hidden spawn fallback.
pub fn tabs_available() -> bool {
    if let Ok(v) = std::env::var("BUFFDECK_WORKER_TABS") {
        let v = v.trim().to_ascii_lowercase();
        if matches!(v.as_str(), "0" | "off" | "false" | "no" | "direct") {
            return false;
        }
    }
    #[cfg(windows)]
    {
        if Path::new(&wt_bin()).is_file() {
            return true;
        }
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft/WindowsApps"));
        }
        dirs.iter()
            .any(|d| d.join("wt.exe").is_file() || d.join("wt.cmd").is_file())
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).any(|d| d.join("tmux").is_file()))
            .unwrap_or(false)
    }
}

#[cfg(windows)]
fn wt_command(args: &[String]) -> std::process::Command {
    let mut cmd = std::process::Command::new("wt.exe");
    cmd.args(args);
    cmd
}

#[cfg(windows)]
fn launch_wt(args: &[String], minimized: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Start-Process with -WindowStyle Minimized keeps the window off the
    // active desktop taskbar focus; the hidden PowerShell itself shows nothing.
    let arg_list = args
        .iter()
        .map(|a| ps_quote(a))
        .collect::<Vec<_>>()
        .join(",");
    let script = format!(
        "Start-Process -FilePath {} -ArgumentList @({}) -WindowStyle {}",
        ps_quote(&wt_bin()),
        arg_list,
        if minimized { "Minimized" } else { "Normal" }
    );
    let status = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-EncodedCommand",
            &base64_utf16(&script),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("cannot run wt.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("could not start wt.exe".into())
    }
}

fn tmux(args: &[String]) -> Result<std::process::Output, String> {
    std::process::Command::new("tmux")
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cannot run tmux: {e}"))
}

/// PowerShell that moves the `buffy-workers` window to desktop 2 (the Dev
/// desktop) by window title with the Windows virtual-desktop COM call that
/// `Work/desk-split/desk-split.ps1` uses. It finds the window by title, moves
/// it with `MoveViewToDesktop`, and never calls `SwitchDesktop`, `ShowWindow`
/// or `SetForegroundWindow`, so it does not activate the window or change its
/// minimized state.
const PLACEMENT_PS: &str = r#"$ErrorActionPreference = 'Stop'
if (-not ('BuffyWorkers.Vd' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace BuffyWorkers {
  [ComImport, Guid("C2F03A33-21F5-47FA-B4BB-156362A2F239")]
  class ImmersiveShell {}

  [ComImport, Guid("6D5140C1-7436-11CE-8034-00AA006009FA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IServiceProvider {
    [PreserveSig] int QueryService(ref Guid guidService, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object ppvObject);
  }

  [ComImport, Guid("92CA9DCD-5622-4BBA-A805-5E9F541BD8C9"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IObjectArray {
    [PreserveSig] int GetCount(out uint count);
    [PreserveSig] int GetAt(uint index, ref Guid riid, [MarshalAs(UnmanagedType.Interface)] out object obj);
  }

  [ComImport, Guid("3F07F4BE-B107-441A-AF0F-39D82529072C"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IVirtualDesktop {
    [PreserveSig] int IsViewVisible(IntPtr view, out int visible);
    [PreserveSig] int GetId(out Guid id);
    [PreserveSig] int GetName(out IntPtr name);
    [PreserveSig] int GetWallpaperPath(out IntPtr path);
    [PreserveSig] int IsRemote(out int remote);
  }

  [ComImport, Guid("53F5CA0B-158F-4124-900C-057158060B27"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IVirtualDesktopManagerInternal {
    [PreserveSig] int GetCount(out uint count);
    [PreserveSig] int MoveViewToDesktop(IntPtr view, IVirtualDesktop desktop);
    [PreserveSig] int CanViewMoveDesktops(IntPtr view, out int can);
    [PreserveSig] int GetCurrentDesktop(out IVirtualDesktop desktop);
    [PreserveSig] int GetDesktops(out IObjectArray desktops);
  }

  [ComImport, Guid("372E1D3B-38D3-42E4-A15B-8AB2B178F513"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IApplicationView { }

  [ComImport, Guid("1841C6D7-4F9D-42C0-AF41-8747538F10E5"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IApplicationViewCollection {
    [PreserveSig] int GetViews(out IObjectArray arr);
    [PreserveSig] int GetViewsByZOrder(out IObjectArray arr);
    [PreserveSig] int GetViewsByAppUserModelId([MarshalAs(UnmanagedType.LPWStr)] string appUserModelId, out IObjectArray arr);
    [PreserveSig] int GetViewForHwnd(IntPtr hwnd, out IApplicationView view);
  }

  public static class Vd {
    [DllImport("ole32.dll")] static extern int CoCreateInstance(ref Guid clsid, IntPtr unk, uint ctx, ref Guid iid, out IntPtr ppv);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int GetWindowTextLength(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] static extern IntPtr GetWindowLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint cmd);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out int val, int size);

    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    static IVirtualDesktopManagerInternal mgr;
    static IServiceProvider sp;

    static void Connect() {
      if (mgr != null) return;
      Guid clsid = new Guid("C2F03A33-21F5-47FA-B4BB-156362A2F239");
      Guid service = new Guid("C5E0CDCA-7B6E-41B2-9FC4-D93975CC467B");
      Guid siid = new Guid("6D5140C1-7436-11CE-8034-00AA006009FA");
      Guid iid = new Guid("53F5CA0B-158F-4124-900C-057158060B27");
      IntPtr p;
      int hr = CoCreateInstance(ref clsid, IntPtr.Zero, 4, ref siid, out p);
      if (hr != 0) throw new COMException("CoCreateInstance failed", hr);
      var provider = (IServiceProvider)Marshal.GetObjectForIUnknown(p);
      Marshal.Release(p);
      sp = provider;
      object o;
      hr = provider.QueryService(ref service, ref iid, out o);
      if (hr != 0) throw new COMException("QueryService failed", hr);
      mgr = (IVirtualDesktopManagerInternal)o;
    }

    static string Title(IntPtr hwnd) {
      var sb = new StringBuilder(512);
      GetWindowText(hwnd, sb, sb.Capacity);
      return sb.ToString();
    }

    static bool IsRealWindow(IntPtr hwnd) {
      if (!IsWindowVisible(hwnd)) return false;
      if (GetWindowTextLength(hwnd) == 0) return false;
      long ex = GetWindowLongPtr(hwnd, -20).ToInt64();
      if ((ex & 0x80) != 0) return false;
      if (GetWindow(hwnd, 4) != IntPtr.Zero) return false;
      int cloaked;
      if (DwmGetWindowAttribute(hwnd, 14, out cloaked, 4) == 0 && cloaked != 0) return false;
      return true;
    }

    static IntPtr FindWindowByTitles(string[] titles) {
      IntPtr found = IntPtr.Zero;
      EnumWindows((h, l) => {
        if (!IsRealWindow(h)) return true;
        string t = Title(h);
        foreach (string c in titles) {
          if (string.Equals(t, c, StringComparison.OrdinalIgnoreCase)) { found = h; return false; }
        }
        return true;
      }, IntPtr.Zero);
      return found;
    }

    public static int MoveTitles(string[] titles, int desktopNumber) {
      Connect();
      for (int attempt = 0; attempt < 24; attempt++) {
        IntPtr hwnd = FindWindowByTitles(titles);
        if (hwnd != IntPtr.Zero) {
          IObjectArray arr;
          if (mgr.GetDesktops(out arr) != 0) return unchecked((int)0x80070057);
          uint n;
          arr.GetCount(out n);
          if (desktopNumber < 1 || (uint)desktopNumber > n) return unchecked((int)0x80070057);
          Guid svc = new Guid("1841C6D7-4F9D-42C0-AF41-8747538F10E5");
          Guid ciid = svc;
          object o;
          int hr = sp.QueryService(ref svc, ref ciid, out o);
          if (hr != 0) return hr;
          var views = (IApplicationViewCollection)o;
          IApplicationView view;
          hr = views.GetViewForHwnd(hwnd, out view);
          if (hr != 0) return hr;
          object d;
          Guid vdiid = new Guid("3F07F4BE-B107-441A-AF0F-39D82529072C");
          if (arr.GetAt((uint)(desktopNumber - 1), ref vdiid, out d) != 0) return unchecked((int)0x80070057);
          IntPtr pv = Marshal.GetIUnknownForObject(view);
          try { return mgr.MoveViewToDesktop(pv, (IVirtualDesktop)d); }
          finally { Marshal.Release(pv); }
        }
        System.Threading.Thread.Sleep(250);
      }
      return unchecked((int)0x80070002);
    }
  }
}
'@
}
"#;

/// Desktop number for buffy-workers: 2, the Dev desktop.
pub const DEV_DESKTOP: u32 = 2;

/// PowerShell script that finds a window by title and moves it to the Dev
/// desktop (desktop 2) without activating it.
pub fn placement_script(titles: &[String]) -> String {
    let list = titles
        .iter()
        .map(|t| ps_quote(t))
        .collect::<Vec<_>>()
        .join(",");
    let mut script = PLACEMENT_PS.to_string();
    script.push_str(&format!(
        "$hr = [BuffyWorkers.Vd]::MoveTitles(@({list}), {DEV_DESKTOP}); if ($hr -ne 0) {{ exit 1 }}\n"
    ));
    script
}

/// Hidden PowerShell call shape for the placement step.
pub fn placement_command(titles: &[String]) -> Vec<String> {
    vec![
        "powershell.exe".into(),
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-EncodedCommand".into(),
        base64_utf16(&placement_script(titles)),
    ]
}

/// Window titles that belong to the one container window: the window name
/// `buffy-workers` first, then the card ids that may be the active tab title.
pub fn placement_titles(root: Option<&Path>, card: &str) -> Vec<String> {
    let mut out = vec![WINDOW.to_string()];
    if let Some(root) = root {
        for w in live_workers(root) {
            if !w.card.is_empty() && !out.contains(&w.card) {
                out.push(w.card);
            }
        }
    }
    let card = card.trim();
    if !card.is_empty() && !out.iter().any(|t| t == card) {
        out.push(card.to_string());
    }
    out
}

/// Run the placement step through `runner` (a mock in tests, hidden
/// PowerShell on Windows).
pub fn place_window_with<F: FnMut(&[String]) -> Result<(), String>>(
    mut runner: F,
    titles: &[String],
) -> Result<(), String> {
    let args = placement_command(titles);
    runner(&args)
}

#[cfg(windows)]
fn run_placement_command(args: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Some((exe, rest)) = args.split_first() else {
        return Err("empty placement command".into());
    };
    let status = std::process::Command::new(exe)
        .args(rest)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("cannot run placement helper: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("could not move buffy-workers to desktop 2".into())
    }
}

/// Move the `buffy-workers` window to the Dev desktop (desktop 2), still
/// minimized and without activating it. Safe to call after every new tab:
/// a tab added to the existing window stays in that window on desktop 2.
pub fn place_worker_window(root: Option<&Path>, card: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let titles = placement_titles(root, card);
        place_window_with(run_placement_command, &titles)
    }
    #[cfg(not(windows))]
    {
        let _ = (root, card);
        Ok(())
    }
}

/// Add one tab for a live worker. Windows Terminal creates the named window
/// minimized if it does not exist and adds the tab without taking focus.
/// The window is then moved to the Dev desktop (desktop 2) by title.
pub fn open_worker_tab(
    root: Option<&Path>,
    dir: &str,
    card: &str,
    command: &[String],
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let args = wt_new_tab_args(WINDOW, dir, card, command);
        launch_wt(&args, true)?;
        let _ = place_worker_window(root, card);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        let joined = command
            .iter()
            .map(|a| sh_quote(a))
            .collect::<Vec<_>>()
            .join(" ");
        let has = tmux(&["has-session".into(), "-t".into(), SESSION.into()])
            .map(|o| o.status.success())
            .unwrap_or(false);
        let args = if has {
            tmux_new_window_args(SESSION, dir, card, &joined)
        } else {
            tmux_new_session_args(SESSION, dir, card, &joined)
        };
        let out = tmux(&args)?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "tmux failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

/// Bring a live worker's tab forward. Only called from a user action (the
/// FOCUS button in the WORKERS card), so opening the window is user-driven.
pub fn focus_worker_tab(root: &Path, card: &str) -> Result<(), String> {
    let live = live_workers(root);
    let local: Vec<&WorkerTab> = live.iter().filter(|w| w.local_running()).collect();
    let Some(index) = local.iter().position(|w| w.card == card) else {
        return Err(format!("no live tab for card {card}"));
    };
    #[cfg(windows)]
    {
        launch_wt(&wt_focus_tab_args(WINDOW, index), false)
    }
    #[cfg(not(windows))]
    {
        let out = tmux(&tmux_focus_args(SESSION, card))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!(
                "tmux failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ))
        }
    }
}

/// Read worker records from `<root>/jobs/*/workers/*.json`.
pub fn worker_records(root: &Path) -> Vec<(PathBuf, Value)> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(root.join("jobs")) else {
        return out;
    };
    let mut machines: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    machines.sort();
    for mdir in machines {
        let wdir = mdir.join("workers");
        let Ok(rd) = fs::read_dir(&wdir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        files.sort();
        for f in files {
            if let Some(rec) = fs::read_to_string(&f)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            {
                out.push((f, rec));
            }
        }
    }
    out
}

fn field(rec: &Value, key: &str) -> String {
    rec.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Live workers (records in state `running` or `queued`), oldest first.
pub fn live_workers(root: &Path) -> Vec<WorkerTab> {
    let mut out: Vec<WorkerTab> = worker_records(root)
        .into_iter()
        .filter_map(|(path, rec)| {
            let state = field(&rec, "state").to_ascii_lowercase();
            if state != "running" && state != "queued" {
                return None;
            }
            let dir = field(&rec, "path");
            Some(WorkerTab {
                id: field(&rec, "id"),
                card: field(&rec, "card"),
                machine: field(&rec, "machine"),
                kind: field(&rec, "kind"),
                dir: if dir.is_empty() {
                    root.to_string_lossy().to_string()
                } else {
                    dir
                },
                log: field(&rec, "log"),
                started: field(&rec, "started"),
                stopped: field(&rec, "stopped"),
                state,
                pid: rec.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32),
                record: path,
            })
        })
        .collect();
    out.sort_by(|a, b| a.started.cmp(&b.started).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Short run time, e.g. `12s`, `5m 3s`, `1h 4m`.
pub fn run_time(started: &str, now: chrono::DateTime<chrono::Utc>) -> String {
    let Ok(t) = chrono::DateTime::parse_from_rfc3339(started) else {
        return "?".into();
    };
    let secs = (now - t.with_timezone(&chrono::Utc)).num_seconds().max(0);
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// Last `lines` lines of a worker log, each line cut to `max_chars`.
pub fn log_tail(path: &str, lines: usize, max_chars: usize) -> Vec<String> {
    if path.trim().is_empty() {
        return Vec::new();
    }
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = all.len().saturating_sub(lines);
    all[start..]
        .iter()
        .map(|l| {
            let t = l.trim();
            if t.chars().count() > max_chars {
                let mut s: String = t.chars().take(max_chars.saturating_sub(1)).collect();
                s.push('…');
                s
            } else {
                t.to_string()
            }
        })
        .collect()
}

/// Card state from `queue.md` and `ledger.md`: `None` when the card is gone
/// or ended (`done`, `parked`, `blocked`).
fn card_is_live(root: &Path, card: &str) -> bool {
    let mut state = String::new();
    if let Ok(text) = fs::read_to_string(root.join("home/jobs/queue.md")) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            let Some(body) = line.strip_prefix('#') else {
                continue;
            };
            let parts: Vec<&str> = body.split('|').map(|s| s.trim()).collect();
            if parts.len() >= 3 && parts[1] == card {
                state = parts[0].to_ascii_lowercase();
                break;
            }
        }
    }
    if let Ok(text) = fs::read_to_string(root.join("home/jobs/ledger.md")) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
            if parts.len() >= 3 && parts[0] == card {
                state = parts[2].to_ascii_lowercase();
                break;
            }
        }
    }
    matches!(state.as_str(), "open" | "queued" | "running" | "building")
}

#[cfg(target_os = "linux")]
fn pid_is_zombie(pid: u32) -> bool {
    // Linux: state field of /proc/<pid>/stat is Z for an exited, unreaped process.
    let Ok(text) = std::fs::read_to_string(format!("/proc/{}/stat", pid)) else {
        return false;
    };
    let Some((_, rest)) = text.rsplit_once(')') else {
        return false;
    };
    matches!(rest.split_whitespace().next(), Some("Z") | Some("X"))
}

#[cfg(not(target_os = "linux"))]
fn pid_is_zombie(_pid: u32) -> bool {
    false
}

fn pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only checks that the pid exists.
        let alive = unsafe { libc::kill(pid as i32, 0) == 0 };
        alive && !pid_is_zombie(pid)
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).contains(&format!("\"{pid}\"")),
            Err(_) => false,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn kill_pid(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: SIGTERM to one pid we started ourselves.
        unsafe { libc::kill(pid as i32, libc::SIGTERM) == 0 }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

fn utc_iso() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn mark_stopped(record: &Path, note: &str) -> bool {
    let Some(mut rec) = fs::read_to_string(record)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return false;
    };
    let Some(obj) = rec.as_object_mut() else {
        return false;
    };
    obj.insert("state".into(), Value::String("stopped".into()));
    obj.insert("stopped".into(), Value::String(utc_iso()));
    obj.insert("note".into(), Value::String(note.to_string()));
    if let Ok(body) = serde_json::to_string_pretty(&rec) {
        let _ = fs::write(record, format!("{body}\n"));
        return true;
    }
    false
}

/// Reconcile live tabs with card and process state: stop a local worker (and
/// so close its tab) when its card ended, and mark a record stopped when its
/// process already ended. Called from the existing BuffDeck tick.
pub fn reconcile(root: &Path) -> bool {
    let mut changed = false;
    for w in live_workers(root) {
        let Some(pid) = w.pid else { continue };
        let alive = pid_alive(pid);
        let note = if !card_is_live(root, &w.card) {
            "card ended"
        } else if !alive {
            "process ended"
        } else {
            continue;
        };
        if alive {
            kill_pid(pid);
        }
        if mark_stopped(&w.record, note) {
            changed = true;
        }
    }
    changed
}

/// Stop every active local worker for a card (called when the card is done).
pub fn stop_card_workers(root: &Path, card: &str) -> usize {
    let mut stopped = 0;
    for w in live_workers(root) {
        if w.card != card || w.pid.is_none() {
            continue;
        }
        if let Some(pid) = w.pid
            && pid_alive(pid)
        {
            kill_pid(pid);
        }
        if mark_stopped(&w.record, "card ended") {
            stopped += 1;
        }
    }
    stopped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wt_new_tab_args_match_the_container_shape() {
        let cmd = vec!["kilo".to_string(), "run".to_string(), "do work".to_string()];
        let args = wt_new_tab_args(WINDOW, r"C:\Work\my app", "B2", &cmd);
        assert_eq!(
            args,
            vec![
                "-w",
                "buffy-workers",
                "new-tab",
                "-d",
                r"C:\Work\my app",
                "--title",
                "B2",
                "--",
                "kilo",
                "run",
                "do work",
            ]
        );
        assert_eq!(
            wt_focus_tab_args(WINDOW, 2),
            vec!["-w", "buffy-workers", "focus-tab", "-t", "2"]
        );
    }

    #[test]
    fn tmux_commands_match_the_session_shape() {
        assert_eq!(
            tmux_new_session_args(SESSION, "/home/b/work", "VC-3", "sh -c 'run'"),
            vec![
                "new-session",
                "-d",
                "-s",
                "buffy-workers",
                "-n",
                "VC-3",
                "-c",
                "/home/b/work",
                "sh -c 'run'",
            ]
        );
        assert_eq!(
            tmux_new_window_args(SESSION, "/home/b/work", "VC-3", "sh -c 'run'"),
            vec![
                "new-window",
                "-d",
                "-t",
                "buffy-workers",
                "-n",
                "VC-3",
                "-c",
                "/home/b/work",
                "sh -c 'run'",
            ]
        );
        assert_eq!(
            tmux_focus_args(SESSION, "VC-3"),
            vec!["select-window", "-t", "buffy-workers:VC-3"]
        );
    }

    #[test]
    fn worker_wrappers_record_pid_and_log() {
        let log = Path::new("/tmp/w.log");
        let pid = Path::new("/tmp/w.pid");
        let argv = vec!["run".to_string(), "it's ok".to_string()];
        let cmd = windows_worker_command("kilo", &argv, log, pid);
        assert_eq!(cmd[0], "powershell.exe");
        assert_eq!(cmd[3], "-EncodedCommand");
        assert!(!cmd[4].is_empty());
        let script = posix_worker_script("kilo", &argv, log, pid);
        assert!(script.contains("echo $$ > '/tmp/w.pid'"));
        assert!(script.contains("exec 'kilo' 'run' 'it'\\''s ok'"));
        assert!(script.ends_with(" > '/tmp/w.log' 2>&1"));
    }

    #[test]
    fn base64_utf16_encodes_like_powershell() {
        // "A" UTF-16LE = 41 00 -> "QQA="; "AB" = 41 00 42 00 -> "QQBCAA=="
        assert_eq!(base64_utf16("A"), "QQA=");
        assert_eq!(base64_utf16("AB"), "QQBCAA==");
    }

    #[test]
    fn run_time_and_log_tail_format() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-25T05:00:10Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(run_time("2026-12-25T05:00:00Z", now), "10s");
        assert_eq!(run_time("2026-12-25T04:55:00Z", now), "5m 10s");
        assert_eq!(run_time("2026-12-25T03:30:00Z", now), "1h 30m");
        assert_eq!(run_time("bad", now), "?");

        let dir = std::env::temp_dir().join(format!("buffdeck-wt-tail-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let log = dir.join("w.log");
        fs::write(&log, "one\ntwo\nthree is a long line\n").unwrap();
        let tail = log_tail(&log.to_string_lossy(), 2, 8);
        assert_eq!(tail, vec!["two".to_string(), "three i…".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reconcile_closes_tab_when_card_ends_and_stops_dead_process() {
        let root = std::env::temp_dir().join(format!(
            "buffdeck-wt-reconcile-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&root);
        let wdir = root.join("jobs/asus/workers");
        fs::create_dir_all(&wdir).unwrap();
        fs::create_dir_all(root.join("home/jobs")).unwrap();
        fs::write(
            root.join("home/jobs/queue.md"),
            "# open | T1 | asus | run a worker | Project: C:/x\n# open | T2 | asus | run another | Project: C:/x\n",
        )
        .unwrap();
        fs::write(
            root.join("home/jobs/ledger.md"),
            "T1 | asus | running | - | 2026-12-25T05:00:00Z\n",
        )
        .unwrap();
        let mut child = std::process::Command::new(if cfg!(windows) { "cmd" } else { "sleep" })
            .args(if cfg!(windows) {
                vec!["/C", "ping -n 30 127.0.0.1 >nul"]
            } else {
                vec!["30"]
            })
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let rec = |id: &str, card: &str, pid: u32| {
            format!(
                r#"{{"id":"{id}","machine":"asus","card":"{card}","kind":"kilo","path":"C:/x","log":"","pid":{pid},"state":"running","started":"2026-12-25T05:00:00Z","stopped":null}}"#
            )
        };
        fs::write(wdir.join("w1.json"), rec("w1", "T1", pid)).unwrap();
        fs::write(wdir.join("w2.json"), rec("w2", "T2", 999_999)).unwrap();
        assert_eq!(live_workers(&root).len(), 2);

        // T1 stays live; T2 has a dead process and is marked stopped.
        assert!(reconcile(&root));
        let rec1: Value =
            serde_json::from_str(&fs::read_to_string(wdir.join("w1.json")).unwrap()).unwrap();
        assert_eq!(rec1["state"], "running");
        let rec2: Value =
            serde_json::from_str(&fs::read_to_string(wdir.join("w2.json")).unwrap()).unwrap();
        assert_eq!(rec2["state"], "stopped");
        assert_eq!(rec2["note"], "process ended");

        // Mark T1 done in the ledger: reconcile stops the process and closes the tab.
        fs::write(
            root.join("home/jobs/ledger.md"),
            "T1 | asus | done | - | 2026-12-25T05:05:00Z\n",
        )
        .unwrap();
        assert!(reconcile(&root));
        let rec1: Value =
            serde_json::from_str(&fs::read_to_string(wdir.join("w1.json")).unwrap()).unwrap();
        assert_eq!(rec1["state"], "stopped");
        assert_eq!(rec1["note"], "card ended");
        let mut dead = false;
        for _ in 0..30 {
            if !pid_alive(pid) {
                dead = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = child.wait();
        assert!(dead, "worker process {pid} still alive after card ended");
        assert!(live_workers(&root).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn placement_call_shape_moves_buffy_workers_to_dev_desktop() {
        // No real window: a mock runner records the call shape.
        let titles = placement_titles(None, "B2");
        assert_eq!(titles[0], "buffy-workers");
        assert!(titles.contains(&"B2".to_string()));
        let mut seen: Vec<String> = Vec::new();
        let out = place_window_with(
            |args: &[String]| {
                seen = args.to_vec();
                Ok(())
            },
            &titles,
        );
        assert!(out.is_ok());
        assert_eq!(seen, placement_command(&titles));
        assert_eq!(seen[0], "powershell.exe");
        assert_eq!(seen[1], "-NoProfile");
        assert_eq!(seen[2], "-NonInteractive");
        assert_eq!(seen[3], "-EncodedCommand");
        assert_eq!(seen[4], base64_utf16(&placement_script(&titles)));
        let script = placement_script(&titles);
        assert!(script.contains("BuffyWorkers.Vd"));
        assert!(script.contains("MoveTitles(@('buffy-workers','B2'), 2)"));
        assert!(script.contains("MoveViewToDesktop"));
        assert!(script.contains("EnumWindows"));
        for forbidden in [
            "SetForegroundWindow",
            "SwitchDesktop",
            "ShowWindow",
            "Start-Process",
        ] {
            assert!(
                !script.contains(forbidden),
                "script must not call {forbidden}"
            );
        }
    }

    #[test]
    fn stop_card_workers_only_stops_that_card() {
        let root = std::env::temp_dir().join(format!(
            "buffdeck-wt-stopcard-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&root);
        let wdir = root.join("jobs/asus/workers");
        fs::create_dir_all(&wdir).unwrap();
        fs::create_dir_all(root.join("home/jobs")).unwrap();
        fs::write(root.join("home/jobs/queue.md"), "# open | T1 | asus | x\n").unwrap();
        fs::write(
            wdir.join("w1.json"),
            r#"{"id":"w1","machine":"asus","card":"T1","kind":"kilo","state":"running","pid":999999,"started":"2026-12-25T05:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!(stop_card_workers(&root, "T1"), 1);
        let rec: Value =
            serde_json::from_str(&fs::read_to_string(wdir.join("w1.json")).unwrap()).unwrap();
        assert_eq!(rec["state"], "stopped");
        assert_eq!(rec["note"], "card ended");
        let _ = fs::remove_dir_all(&root);
    }
}
