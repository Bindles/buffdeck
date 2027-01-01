#requires -Version 5.1
<#
.SYNOPSIS
  Windowed end-to-end test for BuffDeck on Windows (PowerShell 5.1 and 7).

.DESCRIPTION
  Launches the real buffdeck.exe GUI window with isolated temporary homes, so
  the real ~/.config/buffdeck, ~/.config/manicode and
  ~/.config/freebuff-desktop folders are never read or written:

    BUFFDECK_HOME         -> <temp>\buffdeck
    BUFFDECK_DESKTOP_HOME -> <temp>\desktop
    HOME                  -> <temp>\home
    USERPROFILE           -> <temp>\home
    APPDATA, LOCALAPPDATA -> <temp>\appdata\roaming and \local
    FREEBUFF_DESKTOP_STATE_PATH -> <temp>\desktop\state.json

  USERPROFILE, APPDATA and LOCALAPPDATA are redirected too so the ProjMap
  window that the test starts (projmap-win) never reads the real Freebuff
  Desktop state file under the user profile.

  The app opens on CODE with the CODE TERMINAL hook, so one launch covers the
  checks that the headless smoke script (scripts/smoke-windows.ps1) cannot:

    exe-exists      debug buffdeck.exe is present (the dev hooks live only in
                    debug builds)
    projmap-exe     projmap.exe from projmap-win is present
    window          the app process opens a visible "BuffDeck" window with a
                    real size and stays alive
    lock-file       <temp>\buffdeck\instance.lock holds the app PID and the
                    log has the matching "starting (pid N)" line
    ctl-route       `buffdeck msg targets` (loopback control route inside the
                    running app) answers
    temp-home       instance.lock, ctl.env and logs\buffdeck.log were written
                    under the temp home
    tray-icon       with notify_tray on, the hidden "BuffDeckTray" window exists,
                    the shell reports the icon through Shell_NotifyIconGetRect,
                    and the log has "[tray] icon added"
    tray-notice     the startup notice (BUFFDECK_DEV_NOTIFY=1) went through the
                    tray (log "dev notify evidence: sent tray=true") and the
                    tray showed its balloon ("[tray] balloon shown ok=true");
                    skipped with a reason while a fullscreen game is running
                    because desktop notices stay quiet then
    single-instance a second `buffdeck.exe` with the same homes prints
                    "BuffDeck is already running (pid N)", exits 0 quickly,
                    logs the line, and the first window stays open
    code-terminal   the CODE TERMINAL tab starts the default Windows shell
                    (%COMSPEC%, cmd.exe) in the temp project folder, runs
                    `echo shell-ok & exit`, logs shell-ok on the screen text
                    and exit code 0
    projmap-launch  `buffdeck msg projmap` reaches the app's
                    /ctl/open-projmap route, spawns projmap.exe, and a visible
                    "ProjMap" window appears; background open starts it
                    minimized, which still passes (skipped when projmap.exe was
                    already running before the test)
    window-draw     PrintWindow captures the real BuffDeck window; the capture
                    is the size of the window rect and its client area is not
                    blank (distinct colors, non-background pixels, luminance
                    spread)
    projmap-draw    the same capture + drawn-pixel check for the ProjMap
                    window (skipped when projmap-launch is skipped or the
                    window is minimized by the background open)
    projmap-focus   a second `buffdeck msg projmap` reports ProjMap is already
                    open, and only one projmap.exe process exists
    shutdown        closing the app window (WM_CLOSE) exits 0, logs
                    "BuffDeck shutting down", "BuffDeck stopped" and "[tray]
                    icon removed", removes instance.lock, ctl.env and the tray
                    window, and saves ui_state.json
    freecode-worker a second launch (WORKBENCH, BUFFDECK_FREECODE_BIN=temp fake
                    freecode.cmd) receives `msg worker send freecode ...`; the app
                    starts the fake interactive CLI in the freecode terminal tab,
                    types the prompt and Enter, and the fake CLI records
                    `SENT:<text>`; worker status shows `sent` on `freecode terminal`
    freecode-handoff a handoff seeded with `msg handoff send --to freecode` is
                    typed into the freecode terminal WITHOUT Enter
                    (`DRAFT:<text>` recorded, no `SENT:` line) and handoff list
                    shows `loaded freecode`

  The real BuffDeck window, a ProjMap window and one tray balloon are on
  screen during the run. The windows are captured in memory with PrintWindow
  and checked for size and drawn pixels. Pass -ShotDir to save PNG captures
  for a visual review (windows-code.png, windows-projmap.png and, from two
  extra short temp-home launches, windows-workbench.png and windows-config.png
  with the WORKFLOW pills on CONFIG). The shot lines print `SHOT  <name>`; the
  check count is 17. Not covered here: clicking UI controls with the
  real mouse or keyboard, the look of the tray balloon on screen, a real
  Freebuff CLI, a real freecode CLI (the freecode checks start a fake CLI
  through BUFFDECK_FREECODE_BIN), live model calls, and the GitHub Actions
  Windows job.

  The app window is on screen for the duration of the run (about 6 s when all
  checks pass; longer if a step times out). The script stops every process it
  started in its finally block.

.PARAMETER Exe
  Path to the debug buffdeck.exe. Default: <repo>\target\debug\buffdeck.exe.
  Build it with `cargo build --bin buffdeck`; release builds ignore the dev
  hooks, so the code-terminal check needs a debug build.

.PARAMETER ProjMapExe
  Path to projmap.exe. Default: <repo>\projmap-win\target\debug\projmap.exe,
  then <repo>\projmap-win\target\release\projmap.exe. Build it with
  `cargo build --manifest-path projmap-win/Cargo.toml`.

.PARAMETER KeepTemp
  Keep the temporary home folder (path is printed) for debugging.

.PARAMETER ShotDir
  Save PNG captures for a visual review to this folder: windows-code.png
  (CODE with the TERMINAL shell), windows-projmap.png, windows-workbench.png
  (1280x800) and windows-config.png (CONFIG with the advanced cards open in a
  1500-wide window; posted wheel messages scroll the test window to the
  WORKFLOW pills, and Windows clamps the height to the screen). The last two
  come from two extra short launches with the same temp homes; each window is
  closed after its capture (about 10 s more).

.EXAMPLE
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-windows.ps1
#>
param(
    [string]$Exe = "",
    [string]$ProjMapExe = "",
    [switch]$KeepTemp,
    [string]$ShotDir = ""
)

$ErrorActionPreference = "Stop"
$script:Passed = 0
$script:Failed = 0
$script:Skipped = 0

function Write-Pass {
    param([string]$Name, [string]$Detail = "")
    $script:Passed++
    if ($Detail) { Write-Host ("PASS  {0,-16} {1}" -f $Name, $Detail) }
    else { Write-Host ("PASS  {0}" -f $Name) }
}

function Write-Fail {
    param([string]$Name, [string]$Detail = "")
    $script:Failed++
    if ($Detail) { Write-Host ("FAIL  {0,-16} {1}" -f $Name, $Detail) }
    else { Write-Host ("FAIL  {0}" -f $Name) }
}

function Write-Skip {
    param([string]$Name, [string]$Detail = "")
    $script:Skipped++
    if ($Detail) { Write-Host ("SKIP  {0,-16} {1}" -f $Name, $Detail) }
    else { Write-Host ("SKIP  {0}" -f $Name) }
}

function ConvertTo-ArgString {
    param([string[]]$Arguments)
    $parts = @()
    foreach ($a in $Arguments) {
        $s = [string]$a
        if ($s -match '[\s"]') {
            $escaped = $s -replace '"', '\"'
            $parts += ('"' + $escaped + '"')
        }
        else {
            $parts += $s
        }
    }
    return ($parts -join ' ')
}

# Run a child process with captured stdout/stderr, optional extra environment
# variables, and a hard timeout. Uses System.Diagnostics.Process directly so
# PowerShell 5.1 never turns native stderr into a terminating error.
function Invoke-Tool {
    param(
        [string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory = "",
        [hashtable]$EnvVars = @{},
        [int]$TimeoutMs = 60000
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.Arguments = ConvertTo-ArgString $Arguments
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
    $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    if ($WorkingDirectory) { $psi.WorkingDirectory = $WorkingDirectory }
    foreach ($k in $EnvVars.Keys) {
        $psi.EnvironmentVariables[[string]$k] = [string]$EnvVars[$k]
    }

    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    [void]$proc.Start()
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $timedOut = $false
    if (-not $proc.WaitForExit($TimeoutMs)) {
        $timedOut = $true
        try { $proc.Kill() } catch { }
        try { [void]$proc.WaitForExit(3000) } catch { }
    }
    [void]$outTask.Wait(10000)
    [void]$errTask.Wait(10000)
    $stdout = ""
    $stderr = ""
    if ($outTask.IsCompleted -and -not ($outTask.IsFaulted -or $outTask.IsCanceled)) { $stdout = $outTask.Result }
    if ($errTask.IsCompleted -and -not ($errTask.IsFaulted -or $errTask.IsCanceled)) { $stderr = $errTask.Result }
    $code = -1
    if (-not $timedOut) {
        try { $code = $proc.ExitCode } catch { $code = -1 }
    }
    return New-Object PSObject -Property @{
        ExitCode = $code
        StdOut   = $stdout
        StdErr   = $stderr
        TimedOut = $timedOut
    }
}

# Start a GUI process with extra environment variables. The window is created
# on the current desktop (no hidden window, no redirection).
function Start-GuiApp {
    param(
        [string]$FilePath,
        [string]$WorkingDirectory,
        [hashtable]$EnvVars
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $FilePath
    $psi.WorkingDirectory = $WorkingDirectory
    $psi.UseShellExecute = $false
    foreach ($k in $EnvVars.Keys) {
        $psi.EnvironmentVariables[[string]$k] = [string]$EnvVars[$k]
    }
    return [System.Diagnostics.Process]::Start($psi)
}

function Read-LogText {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { return "" }
    try { return [System.IO.File]::ReadAllText($Path, [System.Text.Encoding]::UTF8) } catch { return "" }
}

function Get-LogTail {
    param([string]$Path, [int]$Lines = 4)
    $t = Read-LogText $Path
    if (-not $t) { return "(no log)" }
    $rows = @($t -split "`r?`n" | Where-Object { $_.Trim() })
    return (($rows | Select-Object -Last $Lines) -join " | ")
}

# Capture one window with PrintWindow and measure its client area. A drawn
# window has many colors, a good share of pixels that differ from the
# background, and a real luminance spread; a blank or all-black capture has
# almost none of these. Returns a hashtable (PowerShell 5.1/7 friendly).
function Get-WindowShot {
    param([IntPtr]$Hwnd, [string]$Path = "")
    $shot = [BdWin32]::Capture($Hwnd, [BdWin32]::PW_RENDERFULLCONTENT)
    if (-not $shot.Ok) {
        return @{ Ok = $false; Reason = "PrintWindow returned no pixels"; Width = 0; Height = 0; File = "" }
    }
    $st = [BdWin32]::Analyze($shot)
    $saved = $false
    if ($Path) {
        if ($Path.EndsWith(".png", [System.StringComparison]::OrdinalIgnoreCase)) { $saved = [BdWin32]::SavePng($shot, $Path) }
        else { $saved = [BdWin32]::SaveBmp($shot, $Path) }
    }
    return @{
        Ok      = $true
        Width   = $shot.Width
        Height  = $shot.Height
        Region  = ("{0},{1} {2}x{3}" -f $st.RegionX, $st.RegionY, $st.RegionW, $st.RegionH)
        Colors  = $st.Colors
        QColors = $st.QColors
        NonBg   = $st.NonBg
        Sd      = $st.Sd
        File    = $(if ($saved) { $Path } else { "" })
    }
}

function Test-ShotDrawn {
    param([hashtable]$Shot, [int[]]$WinSize, [int]$MinW, [int]$MinH)
    if (-not $Shot -or -not $Shot.Ok) { return $false }
    if ($Shot.Width -ne $WinSize[0] -or $Shot.Height -ne $WinSize[1]) { return $false }
    if ($Shot.Width -lt $MinW -or $Shot.Height -lt $MinH) { return $false }
    if ($Shot.Colors -lt 64 -or $Shot.QColors -lt 16) { return $false }
    if ($Shot.NonBg -lt 0.05) { return $false }
    return $true
}

# Capture until the window is drawn (first frames can be blank), the window
# process is gone, or the timeout ends. Returns the last capture.
function Wait-DrawnShot {
    param(
        [IntPtr]$Hwnd,
        [string]$Path,
        [int[]]$WinSize,
        [int]$MinW,
        [int]$MinH,
        [scriptblock]$Gone = $null,
        [int]$TimeoutSec = 15
    )
    $shot = @{ Ok = $false; Reason = "not captured"; Width = 0; Height = 0; File = "" }
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        $shot = Get-WindowShot -Hwnd $Hwnd -Path $Path
        if (Test-ShotDrawn -Shot $shot -WinSize $WinSize -MinW $MinW -MinH $MinH) { return $shot }
        if ($Gone -and (& $Gone)) { break }
        Start-Sleep -Milliseconds 300
    }
    return $shot
}

function Format-Shot {
    param([hashtable]$Shot)
    if (-not $Shot) { return "no capture" }
    if (-not $Shot.Ok) { return ("capture failed: " + $Shot.Reason) }
    $file = ""
    if ($Shot.File) { $file = " -> " + $Shot.File }
    return ("{0}x{1} client {2}; {3} colors ({4} quantized); non-bg {5:P1}; luminance sd {6:F1}{7}" -f $Shot.Width, $Shot.Height, $Shot.Region, $Shot.Colors, $Shot.QColors, $Shot.NonBg, $Shot.Sd, $file)
}

function Format-ShotWant {
    param([hashtable]$Shot, [int[]]$WinSize, [int]$MinW, [int]$MinH)
    return ("{0}; want the {1}x{2} window rect (min {3}x{4}) with drawn pixels (>= 64 colors, >= 16 quantized, >= 5% non-bg)" -f (Format-Shot $Shot), $WinSize[0], $WinSize[1], $MinW, $MinH)
}

# Win32 helpers: find a visible top-level window of one PID, read its title and
# size, post WM_CLOSE (the same message the window X button sends), and capture
# a window with PrintWindow (PW_RENDERFULLCONTENT) into a top-down 32-bit DIB so
# the test can check the real drawing without System.Drawing (works on
# PowerShell 5.1 and 7).
if (-not ("BdWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class BdWin32 {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X; public int Y; }
    [StructLayout(LayoutKind.Sequential)]
    public struct BITMAPINFOHEADER {
        public uint biSize; public int biWidth; public int biHeight; public ushort biPlanes; public ushort biBitCount;
        public uint biCompression; public uint biSizeImage; public int biXPelsPerMeter; public int biYPelsPerMeter;
        public uint biClrUsed; public uint biClrImportant;
    }

    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")]
    private static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindow(string lpClassName, string lpWindowName);
    [StructLayout(LayoutKind.Sequential)]
    public struct NOTIFYICONIDENTIFIER { public uint cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
    [DllImport("shell32.dll")]
    private static extern int Shell_NotifyIconGetRect(ref NOTIFYICONIDENTIFIER identifier, out RECT iconLocation);
    [DllImport("user32.dll")] private static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);
    [DllImport("user32.dll")] private static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] private static extern bool ClientToScreen(IntPtr hWnd, ref POINT pt);
    [DllImport("user32.dll")] private static extern IntPtr GetDC(IntPtr hWnd);
    [DllImport("user32.dll")] private static extern int ReleaseDC(IntPtr hWnd, IntPtr hdc);
    [DllImport("gdi32.dll")] private static extern IntPtr CreateCompatibleDC(IntPtr hdc);
    [DllImport("gdi32.dll")] private static extern bool DeleteDC(IntPtr hdc);
    [DllImport("gdi32.dll")] private static extern IntPtr SelectObject(IntPtr hdc, IntPtr obj);
    [DllImport("gdi32.dll")] private static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll")] private static extern IntPtr CreateDIBSection(IntPtr hdc, IntPtr pbmi, uint usage, out IntPtr bits, IntPtr hSection, uint offset);

    public const uint WM_CLOSE = 0x0010;
    public const uint WM_MOUSEMOVE = 0x0200;
    public const uint WM_MOUSEWHEEL = 0x020A;
    public const uint PW_RENDERFULLCONTENT = 0x00000002;

    public static IntPtr MakeLParam(int x, int y) {
        return (IntPtr)((y << 16) | (x & 0xFFFF));
    }

    public static IntPtr MakeWheelWParam(int delta) {
        return (IntPtr)((delta & 0xFFFF) << 16);
    }

    public static IntPtr FindWindowW(string className, string title) {
        return FindWindow(className, title);
    }

    // Rectangle (x, y, w, h) of the notification-area icon that window h with
    // id uID added through Shell_NotifyIcon, or null when the shell does not
    // know the icon.
    public static int[] TrayIconRect(IntPtr h, uint uID) {
        NOTIFYICONIDENTIFIER n = new NOTIFYICONIDENTIFIER();
        n.cbSize = (uint)Marshal.SizeOf(typeof(NOTIFYICONIDENTIFIER));
        n.hWnd = h;
        n.uID = uID;
        RECT r;
        int hr = Shell_NotifyIconGetRect(ref n, out r);
        if (hr != 0) { return null; }
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }

    public static IntPtr FindVisibleWindow(int pid, string titlePart) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            uint wpid;
            GetWindowThreadProcessId(h, out wpid);
            if ((int)wpid != pid) { return true; }
            if (!IsWindowVisible(h)) { return true; }
            string t = WindowTitle(h);
            if (titlePart.Length > 0 && t.IndexOf(titlePart, StringComparison.OrdinalIgnoreCase) < 0) { return true; }
            RECT r;
            if (!GetWindowRect(h, out r)) { return true; }
            if ((r.Right - r.Left) < 200 || (r.Bottom - r.Top) < 100) { return true; }
            found = h;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    // Visible window with an exact title, even when minimized (a background
    // ProjMap open starts minimized, so its rect is the small iconic rect).
    public static IntPtr FindTitledWindow(int pid, string exactTitle) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            uint wpid;
            GetWindowThreadProcessId(h, out wpid);
            if ((int)wpid != pid) { return true; }
            if (!IsWindowVisible(h)) { return true; }
            if (!WindowTitle(h).Trim().Equals(exactTitle, StringComparison.OrdinalIgnoreCase)) { return true; }
            found = h;
            return false;
        }, IntPtr.Zero);
        return found;
    }

    public static string WindowTitle(IntPtr h) {
        StringBuilder sb = new StringBuilder(512);
        GetWindowText(h, sb, sb.Capacity);
        return sb.ToString();
    }

    public static int[] WindowSize(IntPtr h) {
        RECT r;
        if (!GetWindowRect(h, out r)) { return new int[] { 0, 0 }; }
        return new int[] { r.Right - r.Left, r.Bottom - r.Top };
    }

    // One PrintWindow capture: Bgra holds the top-down 32-bit pixels of the
    // whole window rect; ClientX/Y/W/H is the client area inside that image.
    public sealed class Shot {
        public bool Ok;
        public int Width, Height;
        public int ClientX, ClientY, ClientW, ClientH;
        public byte[] Bgra;
    }

    // Drawn-pixel measurements of the client area (or the whole image when the
    // client rectangle is not inside it): distinct colors, 15-bit quantized
    // colors, the share of pixels that differ from the dominant color, and the
    // luminance mean and standard deviation.
    public sealed class ShotStats {
        public int RegionX, RegionY, RegionW, RegionH;
        public int Colors, QColors;
        public double NonBg, Mean, Sd;
    }

    public static Shot Capture(IntPtr hWnd, uint flags) {
        Shot s = new Shot();
        RECT wr;
        if (!GetWindowRect(hWnd, out wr)) { return s; }
        int w = wr.Right - wr.Left, h = wr.Bottom - wr.Top;
        if (w <= 0 || h <= 0 || w > 8192 || h > 8192) { return s; }
        IntPtr screen = GetDC(IntPtr.Zero);
        IntPtr dc = CreateCompatibleDC(screen);
        IntPtr hdr = Marshal.AllocHGlobal(40);
        IntPtr dib = IntPtr.Zero;
        try {
            BITMAPINFOHEADER bi = new BITMAPINFOHEADER();
            bi.biSize = 40; bi.biWidth = w; bi.biHeight = -h; bi.biPlanes = 1; bi.biBitCount = 32;
            bi.biCompression = 0; bi.biSizeImage = (uint)(w * h * 4);
            Marshal.StructureToPtr(bi, hdr, false);
            IntPtr bits;
            dib = CreateDIBSection(dc, hdr, 0, out bits, IntPtr.Zero, 0);
            if (dib == IntPtr.Zero) { return s; }
            IntPtr old = SelectObject(dc, dib);
            bool ok = PrintWindow(hWnd, dc, flags);
            SelectObject(dc, old);
            if (ok && bits != IntPtr.Zero) {
                s.Bgra = new byte[w * h * 4];
                Marshal.Copy(bits, s.Bgra, 0, s.Bgra.Length);
                s.Width = w; s.Height = h; s.Ok = true;
                RECT cr;
                if (GetClientRect(hWnd, out cr)) {
                    POINT p = new POINT(); p.X = 0; p.Y = 0;
                    ClientToScreen(hWnd, ref p);
                    s.ClientX = p.X - wr.Left; s.ClientY = p.Y - wr.Top;
                    s.ClientW = cr.Right - cr.Left; s.ClientH = cr.Bottom - cr.Top;
                }
            }
            return s;
        }
        finally {
            if (dib != IntPtr.Zero) { DeleteObject(dib); }
            Marshal.FreeHGlobal(hdr);
            DeleteDC(dc);
            ReleaseDC(IntPtr.Zero, screen);
        }
    }

    public static ShotStats Analyze(Shot s) {
        ShotStats st = new ShotStats();
        if (s == null || !s.Ok || s.Bgra == null) { return st; }
        int x0 = s.ClientX, y0 = s.ClientY, w = s.ClientW, h = s.ClientH;
        if (w <= 0 || h <= 0 || x0 < 0 || y0 < 0 || x0 + w > s.Width || y0 + h > s.Height) {
            x0 = 0; y0 = 0; w = s.Width; h = s.Height;
        }
        st.RegionX = x0; st.RegionY = y0; st.RegionW = w; st.RegionH = h;
        Dictionary<int, int> counts = new Dictionary<int, int>();
        long total = 0, lsum = 0, lsq = 0;
        for (int y = y0; y < y0 + h; y++) {
            int row = y * s.Width * 4;
            for (int x = x0; x < x0 + w; x++) {
                int i = row + x * 4;
                int b = s.Bgra[i], g = s.Bgra[i + 1], r = s.Bgra[i + 2];
                int c = (r << 16) | (g << 8) | b;
                int n;
                counts.TryGetValue(c, out n);
                counts[c] = n + 1;
                int lum = (r * 299 + g * 587 + b * 114) / 1000;
                lsum += lum; lsq += (long)lum * lum; total++;
            }
        }
        int dom = 0;
        foreach (int v in counts.Values) { if (v > dom) { dom = v; } }
        HashSet<int> qs = new HashSet<int>();
        foreach (int c in counts.Keys) {
            int q = (((c >> 16) & 255) >> 3) << 10 | (((c >> 8) & 255) >> 3) << 5 | ((c & 255) >> 3);
            qs.Add(q);
        }
        st.Colors = counts.Count;
        st.QColors = qs.Count;
        st.NonBg = total > 0 ? 1.0 - (double)dom / total : 0.0;
        double mean = total > 0 ? (double)lsum / total : 0.0;
        double var = total > 0 ? (double)lsq / total - mean * mean : 0.0;
        st.Mean = mean;
        st.Sd = var > 0 ? Math.Sqrt(var) : 0.0;
        return st;
    }

    // Save the capture as a PNG (8-bit RGBA, filter 0, zlib deflate) for the
    // visual review shots (-ShotDir). Pure .NET so PowerShell 5.1 and 7 work.
    public static bool SavePng(Shot s, string path) {
        if (s == null || !s.Ok || s.Bgra == null) { return false; }
        try {
            int w = s.Width, h = s.Height;
            byte[] raw = new byte[h * (1 + w * 4)];
            int p = 0;
            for (int y = 0; y < h; y++) {
                raw[p++] = 0;
                int row = y * w * 4;
                for (int x = 0; x < w; x++) {
                    int i = row + x * 4;
                    raw[p++] = s.Bgra[i + 2];
                    raw[p++] = s.Bgra[i + 1];
                    raw[p++] = s.Bgra[i];
                    raw[p++] = 255;
                }
            }
            byte[] z;
            using (System.IO.MemoryStream ms = new System.IO.MemoryStream()) {
                ms.WriteByte(0x78); ms.WriteByte(0x9C);
                using (System.IO.Compression.DeflateStream ds = new System.IO.Compression.DeflateStream(ms, System.IO.Compression.CompressionMode.Compress, true)) {
                    ds.Write(raw, 0, raw.Length);
                }
                uint a = 1, b = 0;
                for (int i = 0; i < raw.Length; i++) {
                    a = (a + raw[i]) % 65521;
                    b = (b + a) % 65521;
                }
                uint adler = (b << 16) | a;
                ms.WriteByte((byte)(adler >> 24)); ms.WriteByte((byte)(adler >> 16));
                ms.WriteByte((byte)(adler >> 8)); ms.WriteByte((byte)adler);
                z = ms.ToArray();
            }
            byte[] ihdr = new byte[13];
            PutBe(ihdr, 0, (uint)w); PutBe(ihdr, 4, (uint)h);
            ihdr[8] = 8; ihdr[9] = 6; ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;
            using (System.IO.FileStream fs = new System.IO.FileStream(path, System.IO.FileMode.Create)) {
                fs.Write(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, 0, 8);
                WritePngChunk(fs, "IHDR", ihdr);
                WritePngChunk(fs, "IDAT", z);
                WritePngChunk(fs, "IEND", new byte[0]);
            }
            return true;
        }
        catch { return false; }
    }

    private static void PutBe(byte[] buf, int off, uint v) {
        buf[off] = (byte)(v >> 24); buf[off + 1] = (byte)(v >> 16);
        buf[off + 2] = (byte)(v >> 8); buf[off + 3] = (byte)v;
    }

    private static uint PngCrc(byte[] buf, int off, int len) {
        uint c = 0xFFFFFFFFu;
        for (int i = 0; i < len; i++) {
            c ^= buf[off + i];
            for (int k = 0; k < 8; k++) { c = ((c & 1) != 0) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1); }
        }
        return c ^ 0xFFFFFFFFu;
    }

    private static void WritePngChunk(System.IO.Stream fs, string type, byte[] data) {
        byte[] len = new byte[4];
        PutBe(len, 0, (uint)data.Length);
        fs.Write(len, 0, 4);
        byte[] buf = new byte[4 + data.Length];
        for (int i = 0; i < 4; i++) { buf[i] = (byte)type[i]; }
        Array.Copy(data, 0, buf, 4, data.Length);
        fs.Write(buf, 0, buf.Length);
        byte[] crc = new byte[4];
        PutBe(crc, 0, PngCrc(buf, 0, buf.Length));
        fs.Write(crc, 0, 4);
    }

    // Save the capture as a 32-bit BMP for debugging (-KeepTemp).
    public static bool SaveBmp(Shot s, string path) {
        if (s == null || !s.Ok || s.Bgra == null) { return false; }
        try {
            int w = s.Width, h = s.Height, stride = w * 4;
            using (System.IO.FileStream fs = new System.IO.FileStream(path, System.IO.FileMode.Create)) {
                using (System.IO.BinaryWriter bw = new System.IO.BinaryWriter(fs)) {
                    bw.Write((byte)'B'); bw.Write((byte)'M');
                    bw.Write(14 + 40 + stride * h);
                    bw.Write(0); bw.Write(14 + 40);
                    bw.Write(40); bw.Write(w); bw.Write(h);
                    bw.Write((short)1); bw.Write((short)32);
                    bw.Write(0); bw.Write(stride * h);
                    bw.Write(0); bw.Write(0); bw.Write(0); bw.Write(0);
                    for (int y = h - 1; y >= 0; y--) { bw.Write(s.Bgra, y * stride, stride); }
                }
            }
            return true;
        }
        catch { return false; }
    }
}
"@
}

$repo = Split-Path -Parent $PSScriptRoot
$exePath = ""
if ($Exe) {
    $exePath = [System.IO.Path]::GetFullPath($Exe)
}
else {
    $c = Join-Path $repo "target\debug\buffdeck.exe"
    if (Test-Path -LiteralPath $c -PathType Leaf) { $exePath = $c }
}
if (-not $exePath -or -not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    Write-Fail "exe-exists" ("debug buffdeck.exe not found (looked at {0}\target\debug; run `cargo build --bin buffdeck` or pass -Exe)" -f $repo)
    Write-Host "e2e-windows: 0 passed, 1 failed, 0 skipped"
    exit 1
}
Write-Pass "exe-exists" $exePath

$projmapExePath = ""
if ($ProjMapExe) {
    $p = [System.IO.Path]::GetFullPath($ProjMapExe)
    if (Test-Path -LiteralPath $p -PathType Leaf) { $projmapExePath = $p }
}
else {
    foreach ($c in @(
            (Join-Path $repo "projmap-win\target\debug\projmap.exe"),
            (Join-Path $repo "projmap-win\target\release\projmap.exe"))) {
        if (Test-Path -LiteralPath $c -PathType Leaf) { $projmapExePath = $c; break }
    }
}
if ($projmapExePath) {
    Write-Pass "projmap-exe" $projmapExePath
}
else {
    Write-Fail "projmap-exe" ("projmap.exe not found under {0}\projmap-win\target (run `cargo build --manifest-path projmap-win/Cargo.toml` or pass -ProjMapExe)" -f $repo)
}

# Optional PNG captures for the visual review (-ShotDir).
$shotPath = ""
if ($ShotDir) {
    $shotPath = [System.IO.Path]::GetFullPath($ShotDir)
    New-Item -ItemType Directory -Force -Path $shotPath | Out-Null
}

$preProjPids = @(Get-Process -Name projmap -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$spawnedProjPids = @()
$app = $null
$appPid = 0
$tempRoot = ""
$exitCode = 1

try {
    $tempRoot = Join-Path $env:TEMP ("buffdeck-e2e-" + [guid]::NewGuid().ToString("N"))
    $buffHome = Join-Path $tempRoot "buffdeck"
    $deskHome = Join-Path $tempRoot "desktop"
    $fakeHome = Join-Path $tempRoot "home"
    $projDir = Join-Path $tempRoot "project"
    $appDataRoam = Join-Path $tempRoot "appdata\roaming"
    $appDataLocal = Join-Path $tempRoot "appdata\local"
    New-Item -ItemType Directory -Force -Path $buffHome, $deskHome, $fakeHome, $projDir, $appDataRoam, $appDataLocal | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $projDir "hello.txt"), "hello from buffdeck e2e`n")

    $settings = @{ machine_name = "E2E-WIN"; share_fleet = $false; last_cwd = $projDir; notify_tray = $true; one_ui = $false } | ConvertTo-Json
    [System.IO.File]::WriteAllText((Join-Path $buffHome "settings.json"), $settings)
    $uiSeed = @{ window = @{ x = 40; y = 30; w = 1100; h = 700 }; screen = "workbench"; tab = 0 } | ConvertTo-Json
    [System.IO.File]::WriteAllText((Join-Path $buffHome "ui_state.json"), $uiSeed)

    $logPath = Join-Path $buffHome "logs\buffdeck.log"
    $lockPath = Join-Path $buffHome "instance.lock"
    $ctlPath = Join-Path $buffHome "ctl.env"
    $uiPath = Join-Path $buffHome "ui_state.json"
    $uiSeedText = [System.IO.File]::ReadAllText($uiPath)
    $uiSeedTime = (Get-Item -LiteralPath $uiPath).LastWriteTimeUtc

    # Debug-only startup hooks: open CODE, start one TERMINAL shell and type the
    # shell command; the shell is the product's default Windows pick (%COMSPEC%).
    $appEnv = @{
        BUFFDECK_HOME              = $buffHome
        BUFFDECK_DESKTOP_HOME      = $deskHome
        HOME                       = $fakeHome
        USERPROFILE                = $fakeHome
        APPDATA                    = $appDataRoam
        LOCALAPPDATA               = $appDataLocal
        FREEBUFF_DESKTOP_STATE_PATH = (Join-Path $deskHome "state.json")
        BUFFDECK_DEV_NAV      = "code"
        BUFFDECK_DEV_START    = "none"
        BUFFDECK_DEV_CODE_TERM     = "1"
        BUFFDECK_DEV_CODE_TERM_CMD = "echo shell-ok & exit"
        BUFFDECK_DEV_NOTIFY        = "1"
    }
    if ($projmapExePath) { $appEnv["BUFFDECK_PROJMAP_BIN"] = $projmapExePath }
    $app = Start-GuiApp -FilePath $exePath -WorkingDirectory $repo -EnvVars $appEnv
    $appPid = $app.Id

    # 1. The real window: visible top-level "BuffDeck" window with a real size.
    $deadline = (Get-Date).AddSeconds(45)
    $hwnd = [IntPtr]::Zero
    while ((Get-Date) -lt $deadline) {
        if ($app.HasExited) { break }
        $h = [BdWin32]::FindVisibleWindow($appPid, "BuffDeck")
        if ($h -ne [IntPtr]::Zero) { $hwnd = $h; break }
        Start-Sleep -Milliseconds 250
    }

    if ($hwnd -eq [IntPtr]::Zero) {
        $tail = Get-LogTail $logPath 4
        if ($app.HasExited) {
            Write-Fail "window" ("app exited before opening a window (exit={0}); log: {1}" -f $app.ExitCode, $tail)
        }
        else {
            Write-Fail "window" ("no visible 'BuffDeck' window within 45 s (pid {0}); log: {1}" -f $appPid, $tail)
        }
    }
    else {
        $title = [BdWin32]::WindowTitle($hwnd)
        $sz = [BdWin32]::WindowSize($hwnd)
        if ($sz[0] -ge 600 -and $sz[1] -ge 400) {
            Write-Pass "window" ("pid {0}; title '{1}'; {2}x{3}" -f $appPid, $title, $sz[0], $sz[1])
        }
        else {
            Write-Fail "window" ("window too small: {0}x{1} title '{2}'" -f $sz[0], $sz[1], $title)
        }

        # 1b. Drawing check: PrintWindow (PW_RENDERFULLCONTENT) captures the
        #     real window; the capture must match the window rect and its
        #     client area must not be blank. Retry while the first frame draws.
        $shot = Wait-DrawnShot -Hwnd $hwnd -Path (Join-Path $tempRoot "buffdeck-window.bmp") -WinSize $sz -MinW 600 -MinH 400 -Gone { $app.HasExited }
        if (Test-ShotDrawn -Shot $shot -WinSize $sz -MinW 600 -MinH 400) {
            Write-Pass "window-draw" (Format-Shot $shot)
        }
        else {
            Write-Fail "window-draw" (Format-ShotWant -Shot $shot -WinSize $sz -MinW 600 -MinH 400)
        }

        # 2. Instance lock, control file, and startup log line.
        $deadline = (Get-Date).AddSeconds(20)
        $lockOk = $false
        $ctlOk = $false
        $startedOk = $false
        while ((Get-Date) -lt $deadline) {
            if (Test-Path -LiteralPath $lockPath -PathType Leaf) {
                $lt = Read-LogText $lockPath
                if ($lt -match ("(?m)^pid=" + $appPid + "\s*$")) { $lockOk = $true }
            }
            if (Test-Path -LiteralPath $ctlPath -PathType Leaf) { $ctlOk = $true }
            if ((Read-LogText $logPath).Contains("starting (pid $appPid)")) { $startedOk = $true }
            if (($lockOk -and $ctlOk -and $startedOk) -or $app.HasExited) { break }
            Start-Sleep -Milliseconds 250
        }
        if ($lockOk -and $startedOk) {
            Write-Pass "lock-file" ("instance.lock pid={0}; log has starting (pid {0})" -f $appPid)
        }
        else {
            Write-Fail "lock-file" ("lockPidOk={0} startedLog={1} ctlFile={2} lock='{3}'" -f $lockOk, $startedOk, $ctlOk, ((Read-LogText $lockPath) -replace "`r?`n", " "))
        }

        # 3. Loopback control route answered by the running app.
        $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "targets") -WorkingDirectory $repo -EnvVars $appEnv -TimeoutMs 10000
        $targetsOut = $r.StdOut.Trim()
        if (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $targetsOut.Length -gt 0) {
            Write-Pass "ctl-route" ("msg targets exit 0, {0} chars from the running app" -f $targetsOut.Length)
        }
        else {
            Write-Fail "ctl-route" ("exit={0} timedOut={1} err='{2}'" -f $r.ExitCode, $r.TimedOut, $r.StdErr.Trim())
        }

        # 4. Isolation proof: the running app wrote its state under the temp home.
        $homeFiles = @()
        foreach ($f in @($lockPath, $ctlPath, $logPath)) {
            if (Test-Path -LiteralPath $f -PathType Leaf) { $homeFiles += $f.Substring($buffHome.Length + 1) }
        }
        if ($homeFiles.Count -eq 3) {
            Write-Pass "temp-home" ("{0} written under {1}" -f ($homeFiles -join ", "), $buffHome)
        }
        else {
            Write-Fail "temp-home" ("files under temp home: {0}" -f ($homeFiles -join ", "))
        }

        # 5. Tray icon option (settings notify_tray = true): the hidden tray
        #    window exists, the shell reports the icon in the notification area,
        #    and the startup notice went out as a tray balloon.
        $deadline = (Get-Date).AddSeconds(15)
        $trayHwnd = [IntPtr]::Zero
        $trayRect = $null
        while ((Get-Date) -lt $deadline) {
            $trayHwnd = [BdWin32]::FindWindowW("BuffDeckTray", "BuffDeckTray")
            if ($trayHwnd -ne [IntPtr]::Zero) {
                $trayRect = [BdWin32]::TrayIconRect($trayHwnd, 1)
                if ($trayRect -ne $null) { break }
            }
            if ($app.HasExited) { break }
            Start-Sleep -Milliseconds 250
        }
        $lgTray = Read-LogText $logPath
        $trayAdded = $lgTray.Contains("[tray] icon added")
        if ($trayHwnd -ne [IntPtr]::Zero -and $trayRect -ne $null -and $trayAdded) {
            Write-Pass "tray-icon" ("hidden 'BuffDeckTray' window; shell reports icon at {0},{1} {2}x{3}; log '[tray] icon added'" -f $trayRect[0], $trayRect[1], $trayRect[2], $trayRect[3])
        }
        else {
            $trayRows = @($lgTray -split "`r?`n" | Where-Object { $_ -match '\[tray\]' } | Select-Object -Last 3)
            Write-Fail "tray-icon" ("trayHwnd=0x{0:X} rect={1} addedLog={2}; tray log: {3}" -f $trayHwnd.ToInt64(), $(if ($trayRect) { $trayRect -join "," } else { "null" }), $trayAdded, ($trayRows -join " | "))
        }

        $deadline = (Get-Date).AddSeconds(15)
        $balloonLine = ""
        $notifyLine = ""
        while ((Get-Date) -lt $deadline) {
            $lgTray = Read-LogText $logPath
            $rowsT = @($lgTray -split "`r?`n")
            $bt = @($rowsT | Where-Object { $_ -match '\[tray\] balloon shown ok=true title=BuffDeck' } | Select-Object -First 1)
            $nt = @($rowsT | Where-Object { $_ -match 'dev notify evidence: sent tray=true' } | Select-Object -First 1)
            $balloonLine = if ($bt.Count -gt 0) { [string]$bt[0] } else { "" }
            $notifyLine = if ($nt.Count -gt 0) { [string]$nt[0] } else { "" }
            if ($balloonLine -and $notifyLine) { break }
            if ($app.HasExited) { break }
            Start-Sleep -Milliseconds 250
        }
        if ($balloonLine -and $notifyLine) {
            Write-Pass "tray-notice" ("dev notify evidence: sent tray=true; '[tray] balloon shown ok=true' for '{0}'" -f (($balloonLine -replace '^.*balloon shown ', 'balloon shown ').Trim()))
        }
        else {
            # Desktop notices stay quiet while a fullscreen game runs (notify.rs quiet rule).
            $game = @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
                $_.ProcessName -like 'fortniteclient*' -or @('skyrimse', 'tesv', 'gamescope', 'gamemoderun') -contains $_.ProcessName.ToLower()
            } | Select-Object -First 1)
            if ($notifyLine -and $game.Count -gt 0) {
                Write-Skip "tray-notice" ("quiet mode: {0} is running, so desktop notices stay quiet (dev notify evidence: sent tray=true)" -f $game[0].ProcessName)
            }
            else {
                Write-Fail "tray-notice" ("evidence='{0}' balloon='{1}'" -f ("$notifyLine"), ("$balloonLine"))
            }
        }

        # 6. Single-instance lock: a second launch must exit 0 at once and leave
        #    the first window and lock alone.
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $r2 = Invoke-Tool -FilePath $exePath -Arguments @() -WorkingDirectory $repo -EnvVars $appEnv -TimeoutMs 15000
        $sw.Stop()
        $out2 = (($r2.StdOut + " " + $r2.StdErr) -replace "`r?`n", " ").Trim()
        $expect2 = "BuffDeck is already running (pid $appPid)"
        $firstAlive = $false
        if (-not $app.HasExited) {
            $h2 = [BdWin32]::FindVisibleWindow($appPid, "BuffDeck")
            if ($h2 -eq [IntPtr]::Zero) { $h2 = [BdWin32]::FindTitledWindow($appPid, "BuffDeck") }
            if ($h2 -ne [IntPtr]::Zero) { $firstAlive = $true }
        }
        $lockStill = (Read-LogText $lockPath) -match ("(?m)^pid=" + $appPid + "\s*$")
        $logged2 = (Read-LogText $logPath).Contains("another BuffDeck is already running (pid $appPid)")
        if (-not $r2.TimedOut -and $r2.ExitCode -eq 0 -and $out2.Contains($expect2) -and $sw.Elapsed.TotalSeconds -lt 10 -and $firstAlive -and $lockStill -and $logged2) {
            Write-Pass "single-instance" ("second launch exit 0 in {0:N1}s: '{1}'; first window open; lock still pid {2}" -f $sw.Elapsed.TotalSeconds, $out2, $appPid)
        }
        else {
            Write-Fail "single-instance" ("exit={0} timedOut={1} out='{2}' firstAlive={3} lockStill={4} logged={5}" -f $r2.ExitCode, $r2.TimedOut, $out2, $firstAlive, $lockStill, $logged2)
        }

        # 6. CODE TERMINAL shell: cmd.exe (%COMSPEC%) in the temp project, runs
        #    `echo shell-ok & exit`, screen text shows shell-ok, exit code 0.
        $deadline = (Get-Date).AddSeconds(40)
        $termOk = $false
        $termDetail = ""
        while ((Get-Date) -lt $deadline) {
            $lg = Read-LogText $logPath
            $rows = @($lg -split "`r?`n")
            $startedLine = ($rows | Where-Object { $_ -match '\[term\] shell tab 1 started' } | Select-Object -First 1)
            $evLine = ($rows | Where-Object { $_ -match 'dev shell evidence: exit=Some\(0\) saw_shell_ok=true tab=1' } | Select-Object -First 1)
            $exitedLine = ($rows | Where-Object { $_ -match '\[term\] shell tab 1 exited with code Some\(0\)' } | Select-Object -First 1)
            $screenLine = ($rows | Where-Object { $_ -match 'dev shell screen:' -and $_.Contains('shell-ok') } | Select-Object -First 1)
            if ($startedLine -and $evLine -and $exitedLine -and $screenLine) {
                $inFolder = $startedLine.Contains(" in $projDir") -and $exitedLine.Contains("cwd $projDir")
                if ($inFolder) {
                    $termOk = $true
                    $termDetail = ("shell tab 1 started in temp project; 'echo shell-ok & exit' -> shell-ok on screen, exit 0")
                }
                else {
                    $termDetail = ("cwd mismatch: started='{0}' exited='{1}'" -f $startedLine.Trim(), $exitedLine.Trim())
                }
                break
            }
            if ($app.HasExited) { break }
            Start-Sleep -Milliseconds 300
        }
        if ($termOk) {
            Write-Pass "code-terminal" $termDetail
        }
        else {
            $lg = Read-LogText $logPath
            $termRows = @($lg -split "`r?`n" | Where-Object { $_ -match '\[term\]' } | Select-Object -Last 4)
            Write-Fail "code-terminal" ("{0}; term log: {1}" -f $(if ($termDetail) { $termDetail } else { "no shell-ok evidence within 40 s" }), ($termRows -join " | "))
        }

        # 6b. Optional visual-review capture of CODE with the TERMINAL tab.
        if ($shotPath) {
            Start-Sleep -Milliseconds 400
            $codeShot = Wait-DrawnShot -Hwnd $hwnd -Path (Join-Path $shotPath "windows-code.png") -WinSize $sz -MinW 600 -MinH 400 -Gone { $app.HasExited }
            Write-Host ("SHOT  {0,-16} {1}" -f "code-terminal", (Format-Shot $codeShot))
        }

        # 7. ProjMap launch through the running app (/ctl/open-projmap).
        if (-not $projmapExePath) {
            Write-Skip "projmap-launch" "projmap.exe not found"
            Write-Skip "projmap-draw" "projmap.exe not found"
            Write-Skip "projmap-focus" "projmap.exe not found"
        }
        elseif ($preProjPids.Count -gt 0) {
            Write-Skip "projmap-launch" ("projmap already running before the test (pid {0}); close it and rerun" -f ($preProjPids -join ","))
            Write-Skip "projmap-draw" "projmap was already running"
            Write-Skip "projmap-focus" "projmap was already running"
        }
        else {
            $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "projmap") -WorkingDirectory $repo -EnvVars $appEnv -TimeoutMs 20000
            $pOut = (($r.StdOut + " " + $r.StdErr) -replace "`r?`n", " ").Trim()
            $firstOk = (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $pOut.Contains("Opened ProjMap."))
            $projProc = $null
            if ($firstOk) {
                $deadline = (Get-Date).AddSeconds(20)
                while ((Get-Date) -lt $deadline) {
                    $cands = @(Get-Process -Name projmap -ErrorAction SilentlyContinue | Where-Object { $preProjPids -notcontains $_.Id })
                    if ($cands.Count -gt 0) { $projProc = $cands[0]; break }
                    Start-Sleep -Milliseconds 250
                }
            }
            $projPid = 0
            if (-not $firstOk) {
                Write-Fail "projmap-launch" ("msg projmap exit={0} timedOut={1} out='{2}'" -f $r.ExitCode, $r.TimedOut, $pOut)
                Write-Skip "projmap-draw" "ProjMap did not start"
                Write-Skip "projmap-focus" "ProjMap did not start"
            }
            elseif (-not $projProc) {
                Write-Fail "projmap-launch" ("app answered '{0}' but no projmap.exe process appeared within 20 s" -f $pOut)
                Write-Skip "projmap-draw" "ProjMap process not found"
                Write-Skip "projmap-focus" "ProjMap process not found"
            }
            else {
                $projPid = $projProc.Id
                $spawnedProjPids += $projPid
                $deadline = (Get-Date).AddSeconds(25)
                $phwnd = [IntPtr]::Zero
                $pMinimized = $false
                while ((Get-Date) -lt $deadline) {
                    if ($projProc.HasExited) { break }
                    $h = [BdWin32]::FindVisibleWindow($projPid, "ProjMap")
                    if ($h -ne [IntPtr]::Zero) { $phwnd = $h; break }
                    $h = [BdWin32]::FindTitledWindow($projPid, "ProjMap")
                    if ($h -ne [IntPtr]::Zero) { $phwnd = $h; $pMinimized = $true; break }
                    Start-Sleep -Milliseconds 250
                }
                if ($phwnd -eq [IntPtr]::Zero) {
                    Write-Fail "projmap-launch" ("msg projmap said '{0}'; projmap.exe pid {1} started but no visible 'ProjMap' window within 25 s (exited={2})" -f $pOut, $projPid, $projProc.HasExited)
                    Write-Skip "projmap-draw" "no ProjMap window"
                }
                elseif ($pMinimized) {
                    $ptitle = [BdWin32]::WindowTitle($phwnd)
                    Write-Pass "projmap-launch" ("msg projmap -> '{0}'; projmap.exe pid {1}; window '{2}' visible, started minimized (background open)" -f $pOut, $projPid, $ptitle)
                    Write-Skip "projmap-draw" "ProjMap window is minimized (background open); a minimized window has no drawn client area to capture"
                }
                else {
                    $psz = [BdWin32]::WindowSize($phwnd)
                    $ptitle = [BdWin32]::WindowTitle($phwnd)
                    Write-Pass "projmap-launch" ("msg projmap -> '{0}'; projmap.exe pid {1}; window '{2}' {3}x{4}" -f $pOut, $projPid, $ptitle, $psz[0], $psz[1])

                    # 7b. Drawing check for the ProjMap window (same PrintWindow
                    #     capture; ProjMap's minimum window is 1040x680).
                    $pShotFile = $(if ($shotPath) { Join-Path $shotPath "windows-projmap.png" } else { Join-Path $tempRoot "projmap-window.bmp" })
                    $pshot = Wait-DrawnShot -Hwnd $phwnd -Path $pShotFile -WinSize $psz -MinW 1000 -MinH 600 -Gone { $projProc.HasExited }
                    if (Test-ShotDrawn -Shot $pshot -WinSize $psz -MinW 1000 -MinH 600) {
                        Write-Pass "projmap-draw" (Format-Shot $pshot)
                    }
                    else {
                        Write-Fail "projmap-draw" (Format-ShotWant -Shot $pshot -WinSize $psz -MinW 1000 -MinH 600)
                    }
                }

                # 8. Focus path: a second call must find the running ProjMap
                #    (and not start a second one).
                $r2 = Invoke-Tool -FilePath $exePath -Arguments @("msg", "projmap") -WorkingDirectory $repo -EnvVars $appEnv -TimeoutMs 20000
                $pOut2 = (($r2.StdOut + " " + $r2.StdErr) -replace "`r?`n", " ").Trim()
                $procs = @(Get-Process -Name projmap -ErrorAction SilentlyContinue | Where-Object { $preProjPids -notcontains $_.Id })
                if (-not $r2.TimedOut -and $r2.ExitCode -eq 0 -and $pOut2 -eq "ProjMap is already open." -and $procs.Count -eq 1) {
                    Write-Pass "projmap-focus" ("second msg projmap -> '{0}'; projmap.exe count=1" -f $pOut2)
                }
                else {
                    Write-Fail "projmap-focus" ("exit={0} timedOut={1} out='{2}' projmap count={3}" -f $r2.ExitCode, $r2.TimedOut, $pOut2, $procs.Count)
                }

                # Close the ProjMap window this test started before shutdown.
                if (-not $projProc.HasExited) {
                    [void]$projProc.CloseMainWindow()
                    if (-not $projProc.WaitForExit(8000)) {
                        try { $projProc.Kill() } catch { }
                        try { [void]$projProc.WaitForExit(3000) } catch { }
                    }
                }
            }
        }

        # 9. Shutdown: WM_CLOSE on the real window runs the shared shutdown path.
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $posted = [BdWin32]::PostMessage($hwnd, [BdWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        $exited = $app.WaitForExit(25000)
        $sw.Stop()
        if (-not $exited) {
            try { $app.Kill() } catch { }
            try { [void]$app.WaitForExit(3000) } catch { }
            Write-Fail "shutdown" ("WM_CLOSE posted={0}; app did not exit within 25 s (killed)" -f $posted)
        }
        else {
            $app.Refresh()
            $exitNow = $app.ExitCode
            $lg = Read-LogText $logPath
            $down = $lg.Contains("BuffDeck shutting down")
            $stopped = $lg.Contains("BuffDeck stopped")
            $lockGone = -not (Test-Path -LiteralPath $lockPath)
            $ctlGone = -not (Test-Path -LiteralPath $ctlPath)
            $trayRemoved = $lg.Contains("[tray] icon removed")
            $trayGone = ([BdWin32]::FindWindowW("BuffDeckTray", $null) -eq [IntPtr]::Zero)
            $uiOk = $false
            $uiW = 0
            $uiH = 0
            $uiRewritten = $false
            if (Test-Path -LiteralPath $uiPath -PathType Leaf) {
                try {
                    $uiNow = [System.IO.File]::ReadAllText($uiPath)
                    $uiTime = (Get-Item -LiteralPath $uiPath).LastWriteTimeUtc
                    $ui = $uiNow | ConvertFrom-Json
                    if ($ui.window -and [double]$ui.window.w -ge 1 -and [double]$ui.window.h -ge 1) {
                        $uiOk = $true
                        $uiW = [int]$ui.window.w
                        $uiH = [int]$ui.window.h
                    }
                    # The seed file had a different layout, so the app must have
                    # rewritten the file during the run for this to pass.
                    $uiRewritten = ($uiNow -ne $uiSeedText) -and ($uiTime -gt $uiSeedTime)
                }
                catch { }
            }
            if ($exitNow -eq 0 -and $down -and $stopped -and $lockGone -and $ctlGone -and $uiOk -and $uiRewritten -and $trayRemoved -and $trayGone) {
                Write-Pass "shutdown" ("WM_CLOSE -> exit 0 in {0:N1}s; log has shutting down + stopped + tray icon removed; instance.lock, ctl.env and tray window gone; ui_state.json rewritten (window {1}x{2})" -f $sw.Elapsed.TotalSeconds, $uiW, $uiH)
            }
            else {
                Write-Fail "shutdown" ("exit={0} posted={1} downLog={2} stoppedLog={3} lockGone={4} ctlGone={5} uiValid={6} uiRewritten={7} trayRemoved={8} trayGone={9}" -f $exitNow, $posted, $down, $stopped, $lockGone, $ctlGone, $uiOk, $uiRewritten, $trayRemoved, $trayGone)
            }
        }

        # 9b. CORE-9 freecode automatic send + handoff path. Two short launches on
        #     WORKBENCH with BUFFDECK_FREECODE_BIN pointing at a temp fake
        #     interactive CLI (PowerShell raw-key reader, logs DRAFT/SENT lines):
        #     first `msg worker send freecode ...` (auto-launch, type, Enter),
        #     then a seeded freecode handoff typed without Enter (dev hook
        #     BUFFDECK_DEV_HANDOFF_FC).
        if (-not (Test-Path -LiteralPath $lockPath)) {
            $fcDir = Join-Path $tempRoot "freecode-bin"
            New-Item -ItemType Directory -Force -Path $fcDir | Out-Null
            $fcOut = Join-Path $tempRoot "freecode-out.txt"
            $fcLog = Join-Path $tempRoot "freecode-fake.log"
            $fcPs1 = Join-Path $fcDir "fake-freecode.ps1"
            $fcCmd = Join-Path $fcDir "freecode.cmd"
            $ps1Body = @"
`$outFile = '$fcOut'
`$logFile = '$fcLog'
function W([string]`$s) { Add-Content -LiteralPath `$outFile -Value `$s -ErrorAction SilentlyContinue }
Add-Content -LiteralPath `$logFile -Value ("started pid " + `$PID) -ErrorAction SilentlyContinue
[Console]::Out.WriteLine("fake freecode CLI prompt")
[Console]::Out.WriteLine("> ")
[Console]::Out.Flush()
`$buf = ""
try {
  while (`$true) {
    `$k = [Console]::ReadKey(`$true)
    `$c = `$k.KeyChar
    if (`$c -eq [char]13 -or `$c -eq [char]10) {
      W ("SENT:" + `$buf)
      `$buf = ""
      [Console]::Out.WriteLine("GOT prompt")
      [Console]::Out.WriteLine("> ")
      [Console]::Out.Flush()
    } else {
      `$buf += `$c
      W ("DRAFT:" + `$buf)
    }
  }
} catch {
  Add-Content -LiteralPath `$logFile -Value ("readkey failed: " + `$_.Exception.Message) -ErrorAction SilentlyContinue
  while (`$true) {
    `$line = [Console]::In.ReadLine()
    if (`$null -eq `$line) { break }
    W ("SENT:" + `$line)
    [Console]::Out.WriteLine("GOT prompt")
  }
}
"@
            [System.IO.File]::WriteAllText($fcPs1, $ps1Body)
            [System.IO.File]::WriteAllText($fcCmd, "@echo off`r`npowershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$fcPs1`"`r`n")
            $fcEnvBase = $appEnv.Clone()
            foreach ($k in @("BUFFDECK_DEV_CODE_TERM", "BUFFDECK_DEV_CODE_TERM_CMD", "BUFFDECK_DEV_NOTIFY")) { $fcEnvBase.Remove($k) }
            $fcEnvBase["BUFFDECK_DEV_NAV"] = "workbench"
            $fcEnvBase["BUFFDECK_FREECODE_BIN"] = $fcCmd

            # Launch B: worker job for freecode (auto-launch, type, Enter).
            $fcEnvB = $fcEnvBase.Clone()
            $app = Start-GuiApp -FilePath $exePath -WorkingDirectory $repo -EnvVars $fcEnvB
            $appPid = $app.Id
            $fcDeadline = (Get-Date).AddSeconds(45)
            $fcHwnd = [IntPtr]::Zero
            while ((Get-Date) -lt $fcDeadline) {
                if ($app.HasExited) { break }
                $h = [BdWin32]::FindVisibleWindow($appPid, "BuffDeck")
                if ($h -ne [IntPtr]::Zero) { $fcHwnd = $h; break }
                Start-Sleep -Milliseconds 250
            }
            if ($fcHwnd -eq [IntPtr]::Zero) {
                Write-Fail "freecode-worker" ("freecode launch opened no window (exit={0}); log: {1}" -f $app.HasExited, (Get-LogTail $logPath 3))
            }
            else {
                $fcDeadline = (Get-Date).AddSeconds(25)
                while ((Get-Date) -lt $fcDeadline) {
                    if (Test-Path -LiteralPath $ctlPath -PathType Leaf) { break }
                    if ($app.HasExited) { break }
                    Start-Sleep -Milliseconds 250
                }
                Start-Sleep -Milliseconds 800
                $fcSend = Invoke-Tool -FilePath $exePath -Arguments @("msg", "worker", "send", "freecode", "freecode-e2e-check-one") -WorkingDirectory $repo -EnvVars $fcEnvB -TimeoutMs 20000
                $fcSendOut = (($fcSend.StdOut + " " + $fcSend.StdErr) -replace "`r?`n", " ").Trim()
                $fcDeadline = (Get-Date).AddSeconds(45)
                $fcLines = @()
                $fcSawWorker = $false
                while ((Get-Date) -lt $fcDeadline) {
                    $fcText = Read-LogText $fcOut
                    if ($fcText) {
                        $fcLines = @($fcText -split "`r?`n" | Where-Object { $_ })
                        if ($fcLines -contains "SENT:freecode-e2e-check-one") { $fcSawWorker = $true; break }
                    }
                    if ($app.HasExited) { break }
                    Start-Sleep -Milliseconds 300
                }
                $ws = Invoke-Tool -FilePath $exePath -Arguments @("msg", "worker", "status") -WorkingDirectory $repo -EnvVars $fcEnvB -TimeoutMs 15000
                $wsOut = (($ws.StdOut + " " + $ws.StdErr) -replace "`r?`n", " | ").Trim()
                $wsOk = $wsOut.Contains("-> freecode") -and $wsOut.Contains("sent freecode terminal") -and $wsOut.Contains("sent to freecode CLI")
                if ($fcSend.ExitCode -eq 0 -and $fcSawWorker -and $wsOk) {
                    Write-Pass "freecode-worker" ("msg worker send freecode exit 0; fake CLI recorded 'SENT:freecode-e2e-check-one'; worker status: sent on the freecode terminal")
                }
                else {
                    $fcFakeLog = Get-LogTail $fcLog 3
                    Write-Fail "freecode-worker" ("send='{0}' exit={1} sawSent={2} statusOk={3}; worker status: {4}; fake log: {5}; out lines: {6}" -f $fcSendOut, $fcSend.ExitCode, $fcSawWorker, $wsOk, $wsOut, $fcFakeLog, (@($fcLines | Select-Object -Last 4) -join " | "))
                }
                [void][BdWin32]::PostMessage($fcHwnd, [BdWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
                [void]$app.WaitForExit(20000)
                foreach ($fp in @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -and $_.CommandLine.Contains("fake-freecode.ps1") })) {
                    try { Stop-Process -Id $fp.ProcessId -Force -ErrorAction SilentlyContinue } catch { }
                }
                $fcDeadline = (Get-Date).AddSeconds(10)
                while ((Get-Date) -lt $fcDeadline -and (Test-Path -LiteralPath $lockPath)) { Start-Sleep -Milliseconds 200 }
            }

            # Launch C: seeded freecode handoff; Use in freecode types the text
            # without Enter, so the human still presses Enter to send.
            $fcSeed = Invoke-Tool -FilePath $exePath -Arguments @("msg", "handoff", "send", "--to", "freecode", "--from", "e2e", "freecode-e2e-handoff-two") -WorkingDirectory $repo -EnvVars $fcEnvBase -TimeoutMs 15000
            $fcSeedOut = (($fcSeed.StdOut + " " + $fcSeed.StdErr) -replace "`r?`n", " ").Trim()
            $fcHid = ""
            if ($fcSeedOut -match 'Handoff (h\S+) saved for freecode') { $fcHid = $Matches[1] }
            Remove-Item -LiteralPath $fcOut -Force -ErrorAction SilentlyContinue
            $fcEnvC = $fcEnvBase.Clone()
            if ($fcHid) { $fcEnvC["BUFFDECK_DEV_HANDOFF_FC"] = $fcHid }
            $app = Start-GuiApp -FilePath $exePath -WorkingDirectory $repo -EnvVars $fcEnvC
            $appPid = $app.Id
            $fcDeadline = (Get-Date).AddSeconds(45)
            $fcHwnd = [IntPtr]::Zero
            while ((Get-Date) -lt $fcDeadline) {
                if ($app.HasExited) { break }
                $h = [BdWin32]::FindVisibleWindow($appPid, "BuffDeck")
                if ($h -ne [IntPtr]::Zero) { $fcHwnd = $h; break }
                Start-Sleep -Milliseconds 250
            }
            if ($fcHwnd -eq [IntPtr]::Zero) {
                Write-Fail "freecode-handoff" ("handoff launch opened no window (exit={0}); log: {1}" -f $app.HasExited, (Get-LogTail $logPath 3))
            }
            else {
                $fcDeadline = (Get-Date).AddSeconds(45)
                $fcLines = @()
                $fcSawDraft = $false
                $fcSawSent = $false
                $fcSettled = 0
                while ((Get-Date) -lt $fcDeadline) {
                    $fcText = Read-LogText $fcOut
                    if ($fcText) {
                        $fcLines = @($fcText -split "`r?`n" | Where-Object { $_ })
                        if ($fcLines -contains "DRAFT:freecode-e2e-handoff-two") { $fcSawDraft = $true }
                        if (@($fcLines | Where-Object { $_ -like "SENT:*" }).Count -gt 0) { $fcSawSent = $true }
                        if ($fcSawDraft) {
                            # Give an accidental Enter about 1.2 s to show up, then judge.
                            $fcSettled++
                            if ($fcSettled -ge 4) { break }
                        }
                    }
                    if ($app.HasExited) { break }
                    Start-Sleep -Milliseconds 300
                }
                $hl = Invoke-Tool -FilePath $exePath -Arguments @("msg", "handoff", "list") -WorkingDirectory $repo -EnvVars $fcEnvC -TimeoutMs 15000
                $hlOut = (($hl.StdOut + " " + $hl.StdErr) -replace "`r?`n", " | ").Trim()
                $hlOk = $hlOut.Contains("from e2e") -and $hlOut.Contains("loaded freecode") -and $hlOut.Contains("freecode-e2e-handoff-two")
                if ($fcHid -and $fcSawDraft -and -not $fcSawSent -and $hlOk) {
                    Write-Pass "freecode-handoff" ("handoff {0} typed into the freecode terminal without Enter (DRAFT recorded, no SENT line) and handoff list shows 'loaded freecode'" -f $fcHid)
                }
                else {
                    Write-Fail "freecode-handoff" ("seed='{0}' id='{1}' sawDraft={2} sawSent={3} listOk={4}; list: {5}; out lines: {6}" -f $fcSeedOut, $fcHid, $fcSawDraft, $fcSawSent, $hlOk, $hlOut, (@($fcLines | Select-Object -Last 4) -join " | "))
                }
                [void][BdWin32]::PostMessage($fcHwnd, [BdWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
                [void]$app.WaitForExit(20000)
                foreach ($fp in @(Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -and $_.CommandLine.Contains("fake-freecode.ps1") })) {
                    try { Stop-Process -Id $fp.ProcessId -Force -ErrorAction SilentlyContinue } catch { }
                }
                $fcDeadline = (Get-Date).AddSeconds(10)
                while ((Get-Date) -lt $fcDeadline -and (Test-Path -LiteralPath $lockPath)) { Start-Sleep -Milliseconds 200 }
            }
        }

        # 10. Optional visual-review captures of two more screens, each from a
        #     short temp-home launch: WORKBENCH (1280x800) and CONFIG with the
        #     advanced cards open (1500x1500 so the WORKFLOW pills show;
        #     PrintWindow captures the whole window even past the screen).
        if ($shotPath -and -not (Test-Path -LiteralPath $lockPath)) {
            $extraShots = @(
                @{ Name = "workbench"; Screen = "workbench"; Extra = @{}; W = 1280; H = 800; File = "windows-workbench.png" },
                @{ Name = "config"; Screen = "settings"; Extra = @{ BUFFDECK_DEV_SETTINGS_ADV = "1" }; W = 1500; H = 1500; Wheel = 4; File = "windows-config.png" }
            )
            foreach ($es in $extraShots) {
                $uiSeed2 = @{ window = @{ x = 40; y = 30; w = $es.W; h = $es.H }; screen = $es.Screen; tab = 0 } | ConvertTo-Json
                [System.IO.File]::WriteAllText($uiPath, $uiSeed2)
                $env2 = $appEnv.Clone()
                foreach ($k in @("BUFFDECK_DEV_CODE_TERM", "BUFFDECK_DEV_CODE_TERM_CMD", "BUFFDECK_DEV_NOTIFY")) { $env2.Remove($k) }
                $env2["BUFFDECK_DEV_NAV"] = $es.Screen
                foreach ($k in $es.Extra.Keys) { $env2[[string]$k] = [string]$es.Extra[$k] }
                $proc2 = Start-GuiApp -FilePath $exePath -WorkingDirectory $repo -EnvVars $env2
                $shot2Ok = $false
                try {
                    $deadline2 = (Get-Date).AddSeconds(45)
                    $h2 = [IntPtr]::Zero
                    while ((Get-Date) -lt $deadline2) {
                        if ($proc2.HasExited) { break }
                        $h2 = [BdWin32]::FindVisibleWindow($proc2.Id, "BuffDeck")
                        if ($h2 -ne [IntPtr]::Zero) { break }
                        Start-Sleep -Milliseconds 250
                    }
                    if ($h2 -eq [IntPtr]::Zero) {
                        Write-Host ("SHOT  {0,-16} failed: no window (log: {1})" -f $es.Name, (Get-LogTail $logPath 3))
                    }
                    else {
                        Start-Sleep -Milliseconds 1500
                        if ($es.ContainsKey("Wheel")) {
                            # Posted wheel messages scroll the CONFIG page without
                            # touching the real mouse or cursor (test window only).
                            [void][BdWin32]::PostMessage($h2, [BdWin32]::WM_MOUSEMOVE, [IntPtr]::Zero, [BdWin32]::MakeLParam(700, 500))
                            Start-Sleep -Milliseconds 150
                            for ($wi = 0; $wi -lt $es.Wheel; $wi++) {
                                [void][BdWin32]::PostMessage($h2, [BdWin32]::WM_MOUSEWHEEL, [BdWin32]::MakeWheelWParam(-120), [BdWin32]::MakeLParam(740, 530))
                                Start-Sleep -Milliseconds 150
                            }
                            Start-Sleep -Milliseconds 500
                        }
                        $sz2 = [BdWin32]::WindowSize($h2)
                        $shot2 = Wait-DrawnShot -Hwnd $h2 -Path (Join-Path $shotPath $es.File) -WinSize $sz2 -MinW 600 -MinH 400 -Gone { $proc2.HasExited }
                        if (Test-ShotDrawn -Shot $shot2 -WinSize $sz2 -MinW 600 -MinH 400) {
                            $shot2Ok = $true
                            Write-Host ("SHOT  {0,-16} {1}" -f $es.Name, (Format-Shot $shot2))
                        }
                        else {
                            Write-Host ("SHOT  {0,-16} not drawn: {1}" -f $es.Name, (Format-ShotWant -Shot $shot2 -WinSize $sz2 -MinW 600 -MinH 400))
                        }
                        [void][BdWin32]::PostMessage($h2, [BdWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
                        if (-not $proc2.WaitForExit(15000)) {
                            try { $proc2.Kill() } catch { }
                            try { [void]$proc2.WaitForExit(3000) } catch { }
                        }
                    }
                }
                finally {
                    if (-not $proc2.HasExited) {
                        try { $proc2.Kill() } catch { }
                        try { [void]$proc2.WaitForExit(3000) } catch { }
                    }
                }
                $deadline2 = (Get-Date).AddSeconds(10)
                while ((Get-Date) -lt $deadline2 -and (Test-Path -LiteralPath $lockPath)) { Start-Sleep -Milliseconds 200 }
                if (-not $shot2Ok -and -not $proc2.HasExited) { break }
            }
            if ($shotPath) { Write-Host ("shots saved under {0}" -f $shotPath) }
        }
    }
}
finally {
    if ($app) {
        try {
            if (-not $app.HasExited) {
                # Kill the whole tree so a shell child can never outlive the app.
                try {
                    $tkPsi = New-Object System.Diagnostics.ProcessStartInfo
                    $tkPsi.FileName = "taskkill.exe"
                    $tkPsi.Arguments = ("/F /T /PID " + $appPid)
                    $tkPsi.UseShellExecute = $false
                    $tkPsi.CreateNoWindow = $true
                    $tk = [System.Diagnostics.Process]::Start($tkPsi)
                    [void]$tk.WaitForExit(5000)
                }
                catch { }
                if (-not $app.HasExited) {
                    $app.Kill()
                    [void]$app.WaitForExit(3000)
                }
            }
        }
        catch { }
    }
    foreach ($pp in $spawnedProjPids) {
        try {
            $p = Get-Process -Id $pp -ErrorAction SilentlyContinue
            if ($p -and -not $p.HasExited) {
                $p.Kill()
                [void]$p.WaitForExit(3000)
            }
        }
        catch { }
    }
    if ($KeepTemp) {
        Write-Host ("temp kept: {0}" -f $tempRoot)
    }
    else {
        if ($tempRoot) { try { Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue } catch { } }
    }
}

if ($script:Failed -gt 0) { $exitCode = 1 } else { $exitCode = 0 }
Write-Host ("e2e-windows: {0} passed, {1} failed, {2} skipped" -f $script:Passed, $script:Failed, $script:Skipped)
exit $exitCode
