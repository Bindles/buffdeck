#requires -Version 5.1
<#
.SYNOPSIS
  Verify shared notices on a release BuffDeck build: one notices.md line
  shows once, and the drawn toast window stays hidden until a card is active.

.DESCRIPTION
  Runs the real release buffdeck.exe hidden (BUFFDECK_START_HIDDEN=1) with
  isolated temporary homes and a temporary live shared home
  (BUFFDECK_FLOCK_DIR). No real config, loop or flock folder is read or
  written. The check is:

    toast-hidden-at-boot   the 'BuffDeck Notice Toast' window exists and is
                           not visible before any new notice line arrives
    notice-seen-once       one new line (prepended, like notify.py) is added to
                           notices.seen exactly once, with its FNV-64 hash
    toast-visible-or-held  the toast window becomes visible when the desktop
                           accepts notifications; on a busy/fullscreen desktop
                           (QUNS state not 5) it stays hidden by design
    notice-shows-once      the fresh hash stays one entry after 2.5 s and after
                           a full app restart (notices.seen remembers it and no
                           second toast is logged)

  Exit code 0 when every check passes, 1 when a check fails.

.EXAMPLE
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/verify-notices.ps1
#>
param(
    [string]$Exe = "",
    [switch]$KeepTemp
)

$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $repo "target\release\buffdeck.exe" }
if (-not (Test-Path -LiteralPath $Exe)) {
    Write-Output ("fail: release buffdeck.exe not found: {0} (run cargo build --release --bin buffdeck)" -f $Exe)
    exit 1
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path

$script:Passed = 0
$script:Failed = 0
function Write-Pass {
    param([string]$Name, [string]$Detail = "")
    $script:Passed++
    if ($Detail) { Write-Output ("PASS  {0}  {1}" -f $Name, $Detail) }
    else { Write-Output ("PASS  {0}" -f $Name) }
}
function Write-Fail {
    param([string]$Name, [string]$Detail = "")
    $script:Failed++
    if ($Detail) { Write-Output ("FAIL  {0}  {1}" -f $Name, $Detail) }
    else { Write-Output ("FAIL  {0}" -f $Name) }
}

if (-not ("BdNoticeWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class BdNoticeWin32 {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindow(string lpClassName, string lpWindowName);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("shell32.dll")]
    public static extern int SHQueryUserNotificationState(out int state);

    public static IntPtr Find(string title) {
        return FindWindow(null, title);
    }
    public static bool IsVisible(IntPtr h) {
        return h != IntPtr.Zero && IsWindowVisible(h);
    }
    public static int NotificationState() {
        int s = 0;
        return SHQueryUserNotificationState(out s) == 0 ? s : -1;
    }
    public static string Fnv64(string text) {
        ulong h = 14695981039346656037UL;
        foreach (byte b in System.Text.Encoding.UTF8.GetBytes(text)) {
            h ^= b;
            h *= 1099511628211UL;
        }
        return h.ToString("x16");
    }
}
"@
}

function Read-LogText {
    param([string]$Path)
    if (Test-Path -LiteralPath $Path) {
        return [System.IO.File]::ReadAllText($Path)
    }
    return ""
}
function Count-Line {
    param([string]$Text, [string]$Needle)
    if (-not $Needle) { return 0 }
    $n = 0
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line.Contains($Needle)) { $n++ }
    }
    return $n
}

$root = Join-Path ([System.IO.Path]::GetTempPath()) ("buffdeck-notice-verify-" + [Guid]::NewGuid().ToString("N").Substring(0, 10))
$buffHome = Join-Path $root "buffdeck"
$homeDir = Join-Path $root "home"
$flockDir = Join-Path $root "flock"
$noticeHome = Join-Path $flockDir "home"
$loopDir = Join-Path $root "loop"
foreach ($d in @($buffHome, $homeDir, (Join-Path $root "appdata\roaming"), (Join-Path $root "appdata\local"), (Join-Path $root "desktop"), $noticeHome, $loopDir)) {
    New-Item -ItemType Directory -Force -Path $d | Out-Null
}
$logPath = Join-Path $buffHome "logs\buffdeck.log"
$noticePath = Join-Path $noticeHome "notices.md"
$seenPath = Join-Path $noticeHome "notices.seen"
$oldLine = "2026-12-28T09:00:00Z`taw`talert`told line`t-"
[System.IO.File]::WriteAllText($noticePath, "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail`n$oldLine`n", (New-Object System.Text.UTF8Encoding($false)))

$envNames = @(
    "BUFFDECK_HOME", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA",
    "BUFFDECK_DESKTOP_HOME", "FREEBUFF_DESKTOP_STATE_PATH", "BUFFDECK_FLOCK_DIR",
    "BUFFDECK_LOOP_DIR", "BUFFDECK_START_HIDDEN", "BUFFDECK_PHONE_PORT"
)
$saved = @{}
foreach ($n in $envNames) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, "Process") }
function Set-IsolatedEnv {
    $env:BUFFDECK_HOME = $buffHome
    $env:HOME = $homeDir
    $env:USERPROFILE = $homeDir
    $env:APPDATA = Join-Path $root "appdata\roaming"
    $env:LOCALAPPDATA = Join-Path $root "appdata\local"
    $env:BUFFDECK_DESKTOP_HOME = Join-Path $root "desktop"
    $env:FREEBUFF_DESKTOP_STATE_PATH = Join-Path $root "desktop\state.json"
    $env:BUFFDECK_FLOCK_DIR = $flockDir
    $env:BUFFDECK_LOOP_DIR = $loopDir
    $env:BUFFDECK_START_HIDDEN = "1"
    $env:BUFFDECK_PHONE_PORT = "18792"
}
function Restore-Env {
    foreach ($n in $envNames) {
        if ($null -eq $saved[$n]) { Remove-Item -Path ("Env:" + $n) -ErrorAction SilentlyContinue }
        else { Set-Item -Path ("Env:" + $n) -Value $saved[$n] }
    }
}
function Start-App {
    $p = Start-Process -FilePath $Exe -PassThru -WindowStyle Hidden
    return $p
}
function Stop-App {
    param($Proc)
    if ($null -eq $Proc) { return }
    try {
        if (-not $Proc.HasExited) {
            $h = [BdNoticeWin32]::Find("BuffDeck")
            if ($h -ne [IntPtr]::Zero) {
                [void][BdNoticeWin32]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
            }
            if (-not $Proc.WaitForExit(8000)) {
                Stop-Process -Id $Proc.Id -Force -ErrorAction SilentlyContinue
            }
        }
    } catch { }
}

$app = $null
try {
    Set-IsolatedEnv
    $app = Start-App
    $deadline = (Get-Date).AddSeconds(25)
    $baseline = $false
    while ((Get-Date) -lt $deadline) {
        if (Test-Path -LiteralPath $seenPath) { $baseline = $true; break }
        if ($app.HasExited) { break }
        Start-Sleep -Milliseconds 150
    }
    if (-not $baseline) {
        Write-Fail "toast-hidden-at-boot" ("notices.seen baseline was not written; log: " + (Read-LogText $logPath))
        throw "baseline missing"
    }
    $toastHwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        $toastHwnd = [BdNoticeWin32]::Find("BuffDeck Notice Toast")
        if ($toastHwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 150
    }
    if ($toastHwnd -eq [IntPtr]::Zero) {
        Write-Fail "toast-hidden-at-boot" "no 'BuffDeck Notice Toast' window was created"
    } elseif ([BdNoticeWin32]::IsVisible($toastHwnd)) {
        Write-Fail "toast-hidden-at-boot" "toast window is visible before any new notice line"
    } else {
        Write-Pass "toast-hidden-at-boot" "toast window exists and is hidden before a card is active"
    }

    # Prepend one new line, the same order flock notify.py writes.
    $fresh = "2026-12-28T10:00:00Z`taw`ttest`tverify once`t-"
    $freshHash = [BdNoticeWin32]::Fnv64($fresh)
    $oldHash = [BdNoticeWin32]::Fnv64($oldLine)
    [System.IO.File]::WriteAllText($noticePath, "# fl0ck notices: time<TAB>pc<TAB>source<TAB>what<TAB>detail`n$fresh`n$oldLine`n", (New-Object System.Text.UTF8Encoding($false)))
    $deadline = (Get-Date).AddSeconds(8)
    while ((Get-Date) -lt $deadline) {
        $seenText = Read-LogText $seenPath
        if ($seenText -match $freshHash) { break }
        Start-Sleep -Milliseconds 150
    }
    $seenText = Read-LogText $seenPath
    $hashLines = @($seenText -split "`r?`n" | Where-Object { $_ -match '^[0-9a-f]{16}$' })
    if (($seenText -match $freshHash) -and ($seenText -match $oldHash) -and ($hashLines.Count -eq 2)) {
        Write-Pass "notice-seen-once" ("notices.seen has old + fresh hash ({0})" -f $freshHash)
    } else {
        Write-Fail "notice-seen-once" ("seen hashes={0} fresh={1}; seen: {2}" -f $hashLines.Count, ($seenText -match $freshHash), $seenText)
    }

    $needle = "toast: AW | test | verify once"
    $visible = $false
    $deadline = (Get-Date).AddSeconds(3)
    while ((Get-Date) -lt $deadline) {
        if ([BdNoticeWin32]::IsVisible($toastHwnd)) { $visible = $true; break }
        Start-Sleep -Milliseconds 100
    }
    $quns = [BdNoticeWin32]::NotificationState()
    if ($visible) {
        $count = Count-Line (Read-LogText $logPath) $needle
        if ($count -eq 1) {
            Write-Pass "toast-visible-or-held" "desktop accepts alerts; toast window is visible and logged once"
        } else {
            Write-Fail "toast-visible-or-held" ("toast visible but log has {0} toast lines (want 1)" -f $count)
        }
    } elseif ($quns -ne 5) {
        Write-Pass "toast-visible-or-held" ("desktop is busy/fullscreen (QUNS state {0}); toast stays hidden until a card is active" -f $quns)
    } else {
        Write-Fail "toast-visible-or-held" "desktop accepts alerts (QUNS 5) but the toast window stayed hidden"
    }

    Start-Sleep -Milliseconds 2500
    $seenText = Read-LogText $seenPath
    $hashLines = @($seenText -split "`r?`n" | Where-Object { $_ -match '^[0-9a-f]{16}$' })
    $after = Count-Line (Read-LogText $logPath) $needle
    $wantToast = if ($visible) { 1 } else { 0 }
    if (($hashLines.Count -eq 2) -and ($after -eq $wantToast)) {
        Write-Pass "notice-shows-once" ("notices.seen stays 2 hashes and toast log stays {0} after 2.5 s" -f $wantToast)
    } else {
        Write-Fail "notice-shows-once" ("seen hashes={0}, toast lines={1} (want {2})" -f $hashLines.Count, $after, $wantToast)
    }

    # Full restart with the same live home: the saved seen lines stop replay.
    Stop-App $app
    Start-Sleep -Milliseconds 700
    $app = Start-App
    Start-Sleep -Seconds 4
    $seenText = Read-LogText $seenPath
    $hashLines = @($seenText -split "`r?`n" | Where-Object { $_ -match '^[0-9a-f]{16}$' })
    $restartCount = Count-Line (Read-LogText $logPath) $needle
    if (($hashLines.Count -eq 2) -and ($seenText -match $freshHash) -and ($restartCount -eq $wantToast)) {
        Write-Pass "notice-no-replay-after-restart" "restart keeps the same 2 seen hashes and logs no second toast"
    } else {
        Write-Fail "notice-no-replay-after-restart" ("seen hashes={0} fresh={1} toast lines={2} (want {3})" -f $hashLines.Count, ($seenText -match $freshHash), $restartCount, $wantToast)
    }
} catch {
    if ($_.Exception.Message -ne "baseline missing") {
        Write-Fail "verify-notices" $_.Exception.Message
    }
} finally {
    Stop-App $app
    Restore-Env
    if (-not $KeepTemp) {
        Start-Sleep -Milliseconds 400
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    } else {
        Write-Output ("kept temp: {0}" -f $root)
    }
}

Write-Output ("RESULT {0} passed, {1} failed" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) { exit 1 }
exit 0
