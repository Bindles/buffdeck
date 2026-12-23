# Dual-OS hot push (Windows side, owner: windows-buffy).
#
# Builds the release app, commits and pushes main, then tells linux-buffy over
# a2a so the Linux watcher (scripts/dual-os-watch.sh) can pull, rebuild and
# reload. Use -SkipBuild for docs-only pushes and -NoNotify to stay offline.
#
# Windows locks a running exe, so the release path first closes a running
# target\release\buffdeck.exe cleanly (WM_CLOSE, the same message as the window
# X button: it saves state and exits 0), builds, and starts it again when it
# was running before. It never force-kills: if the app does not close within
# 25 s the script stops and asks for a manual close. -SkipBuild leaves a
# running app alone.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/dual-os-hotpush.ps1 [-Message "why"] [-SkipBuild] [-SkipFmt] [-NoNotify]
param(
    [string]$Message = "",
    [switch]$SkipBuild,
    [switch]$SkipFmt,
    [switch]$NoNotify,
    [switch]$NoPush
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repo
$script:releaseAppWasRunning = $false

function Fail([string]$text, [int]$code = 1) {
    Write-Output ("hotpush: FAILED - " + $text)
    exit $code
}

# Win32 helpers: find the app's visible top-level window and post WM_CLOSE.
if (-not ("HotpushWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class HotpushWin32 {
    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    public const uint WM_CLOSE = 0x0010;

    public static IntPtr FindVisibleWindow(int pid, string titlePart) {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr h, IntPtr l) {
            uint wpid;
            GetWindowThreadProcessId(h, out wpid);
            if ((int)wpid != pid) { return true; }
            if (!IsWindowVisible(h)) { return true; }
            StringBuilder sb = new StringBuilder(512);
            GetWindowText(h, sb, sb.Capacity);
            if (titlePart.Length > 0 && sb.ToString().IndexOf(titlePart, StringComparison.OrdinalIgnoreCase) < 0) { return true; }
            RECT r;
            if (!GetWindowRect(h, out r)) { return true; }
            if ((r.Right - r.Left) < 200 || (r.Bottom - r.Top) < 100) { return true; }
            found = h;
            return false;
        }, IntPtr.Zero);
        return found;
    }
}
"@
}

# The release app processes whose exe is exactly $exePath (other builds are
# left alone; only this file is locked by the build).
function Get-ReleaseAppProcesses([string]$exePath) {
    $full = [System.IO.Path]::GetFullPath($exePath)
    $list = @()
    foreach ($p in @(Get-Process -Name "buffdeck" -ErrorAction SilentlyContinue)) {
        $path = ""
        try { $path = $p.Path } catch { $path = "" }
        if (-not $path) { continue }
        try {
            if ([System.IO.Path]::GetFullPath($path) -ieq $full) { $list += $p }
        }
        catch { }
    }
    return $list
}

# Close a running release app cleanly (WM_CLOSE, then wait up to 25 s). Sets
# $script:releaseAppWasRunning = $true when an app was running and is closed.
function Stop-RunningApp([string]$exePath) {
    $procs = @(Get-ReleaseAppProcesses $exePath)
    if ($procs.Count -eq 0) {
        Write-Output "hotpush: BuffDeck is not running (no close needed)"
        return
    }
    $ids = ($procs | ForEach-Object { $_.Id }) -join ", "
    foreach ($p in $procs) {
        $p.Refresh()
        $hwnd = [IntPtr]::Zero
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $p.MainWindowHandle }
        if ($hwnd -eq [IntPtr]::Zero) { $hwnd = [HotpushWin32]::FindVisibleWindow($p.Id, "BuffDeck") }
        if ($hwnd -ne [IntPtr]::Zero) {
            [void][HotpushWin32]::PostMessage($hwnd, [HotpushWin32]::WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        else {
            [void]$p.CloseMainWindow()
        }
    }
    $deadline = (Get-Date).AddSeconds(25)
    while ((Get-Date) -lt $deadline) {
        $alive = @($procs | Where-Object { -not $_.HasExited })
        if ($alive.Count -eq 0) { break }
        Start-Sleep -Milliseconds 200
    }
    $alive = @($procs | Where-Object { -not $_.HasExited })
    if ($alive.Count -gt 0) {
        $left = ($alive | ForEach-Object { $_.Id }) -join ", "
        Fail ("BuffDeck (pid " + $left + ") did not close within 25 s; close it by hand and run hotpush again") 1
    }
    $script:releaseAppWasRunning = $true
    Write-Output ("hotpush: closed running BuffDeck (pid " + $ids + ") cleanly")
}

# Start the release app again in the repo folder, detached from this script.
function Start-ReleaseApp([string]$exePath, [string]$workDir) {
    try {
        $p = Start-Process -FilePath $exePath -WorkingDirectory $workDir -PassThru
        Start-Sleep -Milliseconds 1500
        $p.Refresh()
        if ($p.HasExited) {
            Write-Output ("hotpush: restarted BuffDeck but it exited at once (exit=" + $p.ExitCode + ")")
        }
        else {
            Write-Output ("hotpush: restarted BuffDeck (pid " + $p.Id + ")")
        }
    }
    catch {
        Write-Output ("hotpush: could not restart BuffDeck: " + $_.Exception.Message + " (start " + $exePath + " by hand)")
    }
}

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Fail "git not found" 2 }
$branch = (& git rev-parse --abbrev-ref HEAD 2>$null)
if ($LASTEXITCODE -ne 0) { Fail "not a git repository" 2 }
if (-not $NoPush -and $branch.Trim() -ne "main") { Fail ("not on main (current: " + $branch.Trim() + "); switch to main first") 2 }
if ($NoPush) { Write-Output ("hotpush: -NoPush local build on branch " + $branch.Trim() + " (no push, no notify)") }

if (-not $SkipFmt) {
    & cargo fmt --check
    if ($LASTEXITCODE -ne 0) { Fail "cargo fmt --check failed; run cargo fmt" 1 }
}
if (-not $SkipBuild) {
    $exePath = Join-Path $repo "target\release\buffdeck.exe"
    # Windows locks a running exe: close the release app cleanly before the
    # build, then start it again after the build when it was running before.
    Stop-RunningApp $exePath
    Write-Output "hotpush: building release (cargo build --release --bin buffdeck)..."
    & cargo build --release --bin buffdeck
    $buildCode = $LASTEXITCODE
    $missing = $false
    if ($buildCode -eq 0 -and -not (Test-Path $exePath)) { $missing = $true }
    if ($script:releaseAppWasRunning) { Start-ReleaseApp $exePath $repo }
    if ($buildCode -ne 0) { Fail "release build failed; main was not pushed" 1 }
    if ($missing) { Fail "release binary missing after build" 1 }
    Write-Output ("hotpush: release binary " + $exePath)
}

$dirty = & git status --porcelain
if ($dirty) {
    if (-not $Message) { Fail "working tree is dirty; pass -Message to commit" 2 }
    & git add -A
    if ($LASTEXITCODE -ne 0) { Fail "git add failed" 1 }
    & git commit -m $Message
    if ($LASTEXITCODE -ne 0) { Fail "git commit failed" 1 }
}

if ($NoPush) {
    $sha = (& git rev-parse --short HEAD).Trim()
    $subject = (& git log -1 --format=%s).Trim()
    Write-Output ("hotpush: -NoPush done at " + $sha + " (" + $subject + "), nothing pushed")
    exit 0
}

$env:GIT_TERMINAL_PROMPT = "0"
& git push origin main
if ($LASTEXITCODE -ne 0) { Fail "git push failed; run git pull --ff-only and push again" 1 }

$sha = (& git rev-parse --short HEAD).Trim()
$subject = (& git log -1 --format=%s).Trim()
Write-Output ("hotpush: main at " + $sha + " (" + $subject + ")")

if (-not $NoNotify) {
    $a2aDir = Join-Path $HOME "agent2agent"
    if (Test-Path (Join-Path $a2aDir "a2a")) {
        $note = ("hotpush " + $sha + " " + $subject + " - pull, build release, reload (scripts/dual-os-watch.sh)").Replace("'", "")
        $cmd = "cd ~/agent2agent && ./a2a sync >/dev/null 2>&1; ./a2a send linux-buffy '" + $note + "'"
        try {
            & bash -lc $cmd
            if ($LASTEXITCODE -eq 0) { Write-Output "hotpush: told linux-buffy over a2a" }
            else { Write-Output "hotpush: a2a notify failed (push is fine; tell linux-buffy the sha)" }
        }
        catch { Write-Output "hotpush: a2a notify could not run (push is fine; tell linux-buffy the sha)" }
    }
    else {
        Write-Output "hotpush: a2a hub not found; skipped notify"
    }
}
exit 0
