#requires -Version 5.1
<#
.SYNOPSIS
  Headless smoke test for BuffDeck on Windows (PowerShell 5.1 and 7).

.DESCRIPTION
  Runs BuffDeck CLI surfaces with an isolated temporary home so the real
  ~/.config/buffdeck, ~/.config/manicode and ~/.config/freebuff-desktop folders
  are never read or written:

    BUFFDECK_HOME        -> <temp>\buffdeck
    BUFFDECK_DESKTOP_HOME-> <temp>\desktop
    HOME                 -> <temp>\home

  Checks:
    exe-exists        the BuffDeck binary is present
    version           `buffdeck --version` prints "buffdeck <version>"
    help              `buffdeck msg help` prints the usage text
    doctor            `buffdeck --doctor` prints rows with "App version"
                      (exit code 0 or 1 is normal in a temp home, because the
                      Freebuff CLI is not installed under the temp HOME)
    fleet-json        `buffdeck --fleet-json` prints valid JSON
    goal-cli          `buffdeck msg goal template list --json` works closed
    flow-cli          `buffdeck msg flow status --json` works closed (skipped
                      when Python is not on PATH)
    workflow-cli      `buffdeck msg workflow status --json` works closed, and
                      `set desktop_models` persists in the temp home
    tool-cli          `buffdeck msg tool list` lists the 9 native tools
    tool-help         `buffdeck msg tool help` states the screenshot privacy
                      note, and `tool run` with no task exits 1 with usage
    computer-cli      `buffdeck msg computer status` reports the Windows
                      PowerShell backend with screenshot and input
    desktop-pane      `buffdeck --desktop-pane status` answers
    temp-home         config files were written under the temp home, proving
                      BUFFDECK_HOME isolation (a real Windows GUI build writes
                      machine-id during --fleet-json)

  Not covered here: the visible GUI window, WORKBENCH, CODE terminal tabs,
  ProjMap launch/focus, notifications, and real screenshots or mouse/keyboard
  input. Those need a desktop session (and the Linux UI suites run in WSL
  e2e). This script never launches the GUI.

.PARAMETER Exe
  Path to buffdeck.exe. Default: <repo>\target\debug\buffdeck.exe, then
  <repo>\target\release\buffdeck.exe.

.PARAMETER KeepTemp
  Keep the temporary home folder (path is printed) for debugging.

.EXAMPLE
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/smoke-windows.ps1
#>
param(
    [string]$Exe = "",
    [switch]$KeepTemp
)

$ErrorActionPreference = "Stop"
$script:Passed = 0
$script:Failed = 0
$script:Skipped = 0

function Write-Pass {
    param([string]$Name, [string]$Detail = "")
    $script:Passed++
    if ($Detail) { Write-Host ("PASS  {0,-14} {1}" -f $Name, $Detail) }
    else { Write-Host ("PASS  {0}" -f $Name) }
}

function Write-Fail {
    param([string]$Name, [string]$Detail = "")
    $script:Failed++
    if ($Detail) { Write-Host ("FAIL  {0,-14} {1}" -f $Name, $Detail) }
    else { Write-Host ("FAIL  {0}" -f $Name) }
}

function Write-Skip {
    param([string]$Name, [string]$Detail = "")
    $script:Skipped++
    if ($Detail) { Write-Host ("SKIP  {0,-14} {1}" -f $Name, $Detail) }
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

# Run a child process with captured stdout/stderr and a hard timeout. Uses
# System.Diagnostics.Process directly so PowerShell 5.1 never turns native
# stderr into a terminating NativeCommandError.
function Invoke-Tool {
    param(
        [string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory = "",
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

$repo = Split-Path -Parent $PSScriptRoot
$exePath = ""
if ($Exe) {
    $exePath = [System.IO.Path]::GetFullPath($Exe)
}
else {
    $candidates = @(
        (Join-Path $repo "target\debug\buffdeck.exe"),
        (Join-Path $repo "target\release\buffdeck.exe")
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c -PathType Leaf) { $exePath = $c; break }
    }
}

if (-not $exePath -or -not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
    Write-Host ("FAIL  exe-exists     buffdeck.exe not found (looked at {0}\target\debug and \release; pass -Exe <path>)" -f $repo)
    Write-Host "smoke: 0 passed, 1 failed, 0 skipped"
    exit 1
}
Write-Pass "exe-exists" $exePath

$tempRoot = Join-Path $env:TEMP ("buffdeck-smoke-" + [guid]::NewGuid().ToString("N"))
$buffHome = Join-Path $tempRoot "buffdeck"
$deskHome = Join-Path $tempRoot "desktop"
$fakeHome = Join-Path $tempRoot "home"
New-Item -ItemType Directory -Force -Path $buffHome, $deskHome, $fakeHome | Out-Null

$envNames = @("BUFFDECK_HOME", "BUFFDECK_DESKTOP_HOME", "HOME")
$savedEnv = @{}
foreach ($n in $envNames) {
    $savedEnv[$n] = [Environment]::GetEnvironmentVariable($n, "Process")
}

$exitCode = 1
try {
    $env:BUFFDECK_HOME = $buffHome
    $env:BUFFDECK_DESKTOP_HOME = $deskHome
    $env:HOME = $fakeHome

    # 1. --version
    $r = Invoke-Tool -FilePath $exePath -Arguments @("--version") -WorkingDirectory $repo -TimeoutMs 30000
    $v = ($r.StdOut.Trim())
    if (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $v -match '^buffdeck\s+\S+') {
        Write-Pass "version" $v
    }
    else {
        Write-Fail "version" ("exit={0} out='{1}' err='{2}'" -f $r.ExitCode, $v, $r.StdErr.Trim())
    }

    # 2. msg help
    $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "help") -WorkingDirectory $repo -TimeoutMs 30000
    if (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $r.StdOut -match 'usage:' -and $r.StdOut -match 'buffdeck-msg') {
        $lines = @($r.StdOut -split "`r?`n").Count
        Write-Pass "help" ("buffdeck msg help: {0} lines" -f $lines)
    }
    else {
        Write-Fail "help" ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
    }

    # 3. --doctor (exit 1 is expected in a temp home: the Freebuff CLI is absent)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("--doctor") -WorkingDirectory $repo -TimeoutMs 120000
    $rows = @($r.StdOut -split "`r?`n" | Where-Object { $_ -match '^(PASS|WARN|FAIL)\s{2}' })
    $hasVersionRow = $r.StdOut -match 'App version: buffdeck v'
    $panicked = ($r.StdErr -match 'panicked') -or ($r.StdOut -match 'panicked')
    if (-not $r.TimedOut -and ($r.ExitCode -eq 0 -or $r.ExitCode -eq 1) -and $hasVersionRow -and $rows.Count -ge 5 -and -not $panicked) {
        $p = @($rows | Where-Object { $_ -match '^PASS' }).Count
        $w = @($rows | Where-Object { $_ -match '^WARN' }).Count
        $f = @($rows | Where-Object { $_ -match '^FAIL' }).Count
        Write-Pass "doctor" ("exit={0}; {1} rows ({2} PASS, {3} WARN, {4} FAIL in temp home)" -f $r.ExitCode, $rows.Count, $p, $w, $f)
    }
    else {
        Write-Fail "doctor" ("exit={0} rows={1} versionRow={2} panicked={3} err='{4}'" -f $r.ExitCode, $rows.Count, $hasVersionRow, $panicked, $r.StdErr.Trim())
    }

    # 4. --fleet-json (also creates <BUFFDECK_HOME>\machine-id)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("--fleet-json") -WorkingDirectory $repo -TimeoutMs 60000
    $fleetOk = $false
    $fleetDetail = ""
    if (-not $r.TimedOut -and $r.ExitCode -eq 0) {
        try {
            $json = $r.StdOut | ConvertFrom-Json
            if ($json.version -and $json.machine_id) {
                $fleetOk = $true
                $fleetDetail = ("version={0} machine_id={1}" -f $json.version, $json.machine_id)
            }
            else {
                $fleetDetail = "JSON missing version or machine_id"
            }
        }
        catch {
            $fleetDetail = ("invalid JSON: {0}" -f $_.Exception.Message)
        }
    }
    else {
        $fleetDetail = ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
    }
    if ($fleetOk) { Write-Pass "fleet-json" $fleetDetail } else { Write-Fail "fleet-json" $fleetDetail }

    # 5. Closed-app goal CLI
    $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "goal", "template", "list", "--json") -WorkingDirectory $repo -TimeoutMs 30000
    $goalOk = $false
    $goalDetail = ""
    if (-not $r.TimedOut -and $r.ExitCode -eq 0) {
        try {
            $json = $r.StdOut | ConvertFrom-Json
            if ($json.ok -eq $true) {
                $goalOk = $true
                $count = @($json.templates).Count
                $goalDetail = ("ok=true templates={0}" -f $count)
            }
            else {
                $goalDetail = "ok is not true"
            }
        }
        catch {
            $goalDetail = ("invalid JSON: {0}" -f $_.Exception.Message)
        }
    }
    else {
        $goalDetail = ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
    }
    if ($goalOk) { Write-Pass "goal-cli" $goalDetail } else { Write-Fail "goal-cli" $goalDetail }

    # 6. Closed-app Flowkit CLI (needs Python on PATH; skip when absent)
    $python = Get-Command python -ErrorAction SilentlyContinue
    if (-not $python) {
        Write-Skip "flow-cli" "python not on PATH"
    }
    else {
        $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "flow", "status", "--json") -WorkingDirectory $repo -TimeoutMs 60000
        $flowOk = $false
        $flowDetail = ""
        if (-not $r.TimedOut -and $r.ExitCode -eq 0) {
            try {
                $json = $r.StdOut | ConvertFrom-Json
                if ($json.ok -eq $true) {
                    $flowOk = $true
                    $summary = ([string]$json.summary) -replace '[^\x20-\x7E]', '-'
                    $flowDetail = ("ok=true summary='{0}'" -f $summary)
                }
                else {
                    $flowDetail = "ok is not true"
                }
            }
            catch {
                $flowDetail = ("invalid JSON: {0} err='{1}'" -f $_.Exception.Message, $r.StdErr.Trim())
            }
        }
        else {
            $flowDetail = ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
        }
        if ($flowOk) { Write-Pass "flow-cli" $flowDetail } else { Write-Fail "flow-cli" $flowDetail }
    }

    # 7. Closed-app workflow preset CLI (status -> set -> status in temp home)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "workflow", "status", "--json") -WorkingDirectory $repo -TimeoutMs 30000
    $wfOk = $false
    $wfDetail = ""
    if (-not $r.TimedOut -and $r.ExitCode -eq 0) {
        try {
            $wf = $r.StdOut | ConvertFrom-Json
            if ($wf.ok -eq $true -and [string]$wf.preset -eq "freebuff_center") {
                $set = Invoke-Tool -FilePath $exePath -Arguments @("msg", "workflow", "set", "desktop_models") -WorkingDirectory $repo -TimeoutMs 30000
                if (-not $set.TimedOut -and $set.ExitCode -eq 0) {
                    $r2 = Invoke-Tool -FilePath $exePath -Arguments @("msg", "workflow", "status", "--json") -WorkingDirectory $repo -TimeoutMs 30000
                    $wf2 = $null
                    try { $wf2 = $r2.StdOut | ConvertFrom-Json } catch { }
                    if (-not $r2.TimedOut -and $r2.ExitCode -eq 0 -and $wf2 -and $wf2.ok -eq $true -and [string]$wf2.preset -eq "desktop_models") {
                        $wfOk = $true
                        $wfDetail = "status=freebuff_center; set desktop_models; status=desktop_models"
                    }
                    else {
                        $wfDetail = ("after set: exit={0} preset='{1}'" -f $r2.ExitCode, $wf2.preset)
                    }
                }
                else {
                    $wfDetail = ("set failed: exit={0} err='{1}'" -f $set.ExitCode, $set.StdErr.Trim())
                }
            }
            else {
                $wfDetail = ("unexpected initial status: ok={0} preset='{1}'" -f $wf.ok, $wf.preset)
            }
        }
        catch {
            $wfDetail = ("invalid JSON: {0}" -f $_.Exception.Message)
        }
    }
    else {
        $wfDetail = ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
    }
    if ($wfOk) { Write-Pass "workflow-cli" $wfDetail } else { Write-Fail "workflow-cli" $wfDetail }

    # 8. Native tool list (closed app, no network)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "tool", "list") -WorkingDirectory $repo -TimeoutMs 30000
    $rows = @($r.StdOut -split "`r?`n" | Where-Object { $_.Trim() })
    $names = @($rows | ForEach-Object { ($_ -split '\s+')[0] })
    $want = @("read_file", "list_dir", "search_files", "git_status", "git_diff", "write_file", "run_command", "computer_screenshot", "computer_action")
    $missing = @($want | Where-Object { $names -notcontains $_ })
    if (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $rows.Count -eq 9 -and $missing.Count -eq 0) {
        Write-Pass "tool-cli" ("exit=0; {0} tools incl. computer_screenshot, computer_action" -f $rows.Count)
    }
    else {
        Write-Fail "tool-cli" ("exit={0} rows={1} missing='{2}' err='{3}'" -f $r.ExitCode, $rows.Count, ($missing -join ","), $r.StdErr.Trim())
    }

    # 9. Tool help privacy note and `tool run` usage error
    $h = Invoke-Tool -FilePath $exePath -Arguments @("msg", "tool", "help") -WorkingDirectory $repo -TimeoutMs 30000
    $u = Invoke-Tool -FilePath $exePath -Arguments @("msg", "tool", "run") -WorkingDirectory $repo -TimeoutMs 30000
    $helpOk = (-not $h.TimedOut -and $h.ExitCode -eq 0 -and $h.StdOut -match 'usage: buffdeck-msg tool run' -and $h.StdOut -match 'screenshot to the model provider')
    $usageOk = (-not $u.TimedOut -and $u.ExitCode -ne 0 -and ($u.StdErr + $u.StdOut) -match 'missing task' -and ($u.StdErr + $u.StdOut) -match 'usage: buffdeck-msg tool run')
    if ($helpOk -and $usageOk) {
        Write-Pass "tool-help" ("help states screenshot privacy; tool run with no task exits {0} with usage" -f $u.ExitCode)
    }
    else {
        Write-Fail "tool-help" ("helpOk={0} usageOk={1} helpExit={2} runExit={3} err='{4}'" -f $helpOk, $usageOk, $h.ExitCode, $u.ExitCode, $u.StdErr.Trim())
    }

    # 10. Computer-use bridge status (headless probe; no screenshot or input sent)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("msg", "computer", "status") -WorkingDirectory $repo -TimeoutMs 30000
    $cs = $r.StdOut
    $compOk = (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $cs -match '(?m)^os:\s*windows' -and $cs -match '(?m)^backend:\s*powershell' -and $cs -match '(?m)^screenshot:\s*yes' -and $cs -match '(?m)^input:\s*yes')
    if ($compOk) {
        $first = @($cs -split "`r?`n" | Where-Object { $_.Trim() })[0]
        Write-Pass "computer-cli" ("{0}; backend=powershell; screenshot=yes; input=yes" -f $first.Trim())
    }
    else {
        Write-Fail "computer-cli" ("exit={0} out='{1}' err='{2}'" -f $r.ExitCode, ($cs -replace "`r?`n", " | ").Trim(), $r.StdErr.Trim())
    }

    # 11. --desktop-pane status (headless read-only probe)
    $r = Invoke-Tool -FilePath $exePath -Arguments @("--desktop-pane", "status") -WorkingDirectory $repo -TimeoutMs 30000
    $first = @($r.StdOut -split "`r?`n" | Where-Object { $_.Trim() })[0]
    if (-not $r.TimedOut -and $r.ExitCode -eq 0 -and $first) {
        Write-Pass "desktop-pane" $first.Trim()
    }
    else {
        Write-Fail "desktop-pane" ("exit={0} err='{1}'" -f $r.ExitCode, $r.StdErr.Trim())
    }

    # 12. Isolation proof: --fleet-json must write machine-id into the temp home
    $cid = Join-Path $buffHome "machine-id"
    if (Test-Path -LiteralPath $cid -PathType Leaf) {
        $size = (Get-Item -LiteralPath $cid).Length
        if ($size -gt 0) {
            Write-Pass "temp-home" ("machine-id written under {0}" -f $buffHome)
        }
        else {
            Write-Fail "temp-home" "machine-id is empty"
        }
    }
    else {
        $files = @(Get-ChildItem -LiteralPath $tempRoot -Recurse -File -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName })
        Write-Fail "temp-home" ("machine-id missing under {0}; temp files: {1}" -f $buffHome, ($files -join ", "))
    }
}
finally {
    foreach ($n in $envNames) {
        [Environment]::SetEnvironmentVariable($n, $savedEnv[$n], "Process")
    }
    if ($KeepTemp) {
        Write-Host ("temp kept: {0}" -f $tempRoot)
    }
    else {
        try { Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue } catch { }
    }
}

if ($script:Failed -gt 0) { $exitCode = 1 } else { $exitCode = 0 }
Write-Host ("smoke: {0} passed, {1} failed, {2} skipped" -f $script:Passed, $script:Failed, $script:Skipped)
exit $exitCode
