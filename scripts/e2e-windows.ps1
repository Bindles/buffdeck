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
                    tray showed its balloon ("[tray] balloon shown ok=true")
    single-instance a second `buffdeck.exe` with the same homes prints
                    "BuffDeck is already running (pid N)", exits 0 quickly,
                    logs the line, and the first window stays open
    code-terminal   the CODE TERMINAL tab starts the default Windows shell
                    (%COMSPEC%, cmd.exe) in the temp project folder, runs
                    `echo shell-ok & exit`, logs shell-ok on the screen text
                    and exit code 0
    projmap-launch  `buffdeck msg projmap` reaches the app's
                    /ctl/open-projmap route, spawns projmap.exe, and a visible
                    "ProjMap" window appears (skipped when projmap.exe was
                    already running before the test)
    projmap-focus   a second `buffdeck msg projmap` reports ProjMap is already
                    open, and only one projmap.exe process exists
    shutdown        closing the app window (WM_CLOSE) exits 0, logs
                    "BuffDeck shutting down", "BuffDeck stopped" and "[tray]
                    icon removed", removes instance.lock, ctl.env and the tray
                    window, and saves ui_state.json

  The real BuffDeck window, a ProjMap window and one tray balloon are on
  screen during the run. Not covered here: clicking UI controls with the real
  mouse or keyboard, pixel screenshots of the window, the look of the tray
  balloon on screen, a real Freebuff CLI or live model calls, and the GitHub
  Actions Windows job.

  The app window is on screen for the duration of the run (about 5 s when all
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

.EXAMPLE
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/e2e-windows.ps1
#>
param(
    [string]$Exe = "",
    [string]$ProjMapExe = "",
    [switch]$KeepTemp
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

# Win32 helpers: find a visible top-level window of one PID, read its title and
# size, and post WM_CLOSE (the same message the window X button sends).
if (-not ("BdWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class BdWin32 {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }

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

    public const uint WM_CLOSE = 0x0010;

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

    $settings = @{ machine_name = "E2E-WIN"; share_fleet = $false; last_cwd = $projDir; notify_tray = $true } | ConvertTo-Json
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
            $balloonLine = [string]($rowsT | Where-Object { $_ -match '\[tray\] balloon shown ok=true title=BuffDeck' } | Select-Object -First 1)
            $notifyLine = [string]($rowsT | Where-Object { $_ -match 'dev notify evidence: sent tray=true' } | Select-Object -First 1)
            if ($balloonLine -and $notifyLine) { break }
            if ($app.HasExited) { break }
            Start-Sleep -Milliseconds 250
        }
        if ($balloonLine -and $notifyLine) {
            Write-Pass "tray-notice" ("dev notify evidence: sent tray=true; '[tray] balloon shown ok=true' for '{0}'" -f (($balloonLine -replace '^.*balloon shown ', 'balloon shown ').Trim()))
        }
        else {
            Write-Fail "tray-notice" ("evidence='{0}' balloon='{1}'" -f $notifyLine.Trim(), $balloonLine.Trim())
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

        # 7. ProjMap launch through the running app (/ctl/open-projmap).
        if (-not $projmapExePath) {
            Write-Skip "projmap-launch" "projmap.exe not found"
            Write-Skip "projmap-focus" "projmap.exe not found"
        }
        elseif ($preProjPids.Count -gt 0) {
            Write-Skip "projmap-launch" ("projmap already running before the test (pid {0}); close it and rerun" -f ($preProjPids -join ","))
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
                Write-Skip "projmap-focus" "ProjMap did not start"
            }
            elseif (-not $projProc) {
                Write-Fail "projmap-launch" ("app answered '{0}' but no projmap.exe process appeared within 20 s" -f $pOut)
                Write-Skip "projmap-focus" "ProjMap process not found"
            }
            else {
                $projPid = $projProc.Id
                $spawnedProjPids += $projPid
                $deadline = (Get-Date).AddSeconds(25)
                $phwnd = [IntPtr]::Zero
                while ((Get-Date) -lt $deadline) {
                    if ($projProc.HasExited) { break }
                    $h = [BdWin32]::FindVisibleWindow($projPid, "ProjMap")
                    if ($h -ne [IntPtr]::Zero) { $phwnd = $h; break }
                    Start-Sleep -Milliseconds 250
                }
                if ($phwnd -eq [IntPtr]::Zero) {
                    Write-Fail "projmap-launch" ("msg projmap said '{0}'; projmap.exe pid {1} started but no visible 'ProjMap' window within 25 s (exited={2})" -f $pOut, $projPid, $projProc.HasExited)
                }
                else {
                    $psz = [BdWin32]::WindowSize($phwnd)
                    $ptitle = [BdWin32]::WindowTitle($phwnd)
                    Write-Pass "projmap-launch" ("msg projmap -> '{0}'; projmap.exe pid {1}; window '{2}' {3}x{4}" -f $pOut, $projPid, $ptitle, $psz[0], $psz[1])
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
