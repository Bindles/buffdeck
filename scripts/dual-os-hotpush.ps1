# Dual-OS hot push (Windows side, owner: windows-buffy).
#
# Builds the release app, commits and pushes main, then tells linux-buffy over
# a2a so the Linux watcher (scripts/dual-os-watch.sh) can pull, rebuild and
# reload. Use -SkipBuild for docs-only pushes and -NoNotify to stay offline.
#
# Usage:
#   powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts/dual-os-hotpush.ps1 [-Message "why"] [-SkipBuild] [-SkipFmt] [-NoNotify]
param(
    [string]$Message = "",
    [switch]$SkipBuild,
    [switch]$SkipFmt,
    [switch]$NoNotify
)
$ErrorActionPreference = "Stop"
$repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $repo

function Fail([string]$text, [int]$code = 1) {
    Write-Output ("hotpush: FAILED - " + $text)
    exit $code
}

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Fail "git not found" 2 }
$branch = (& git rev-parse --abbrev-ref HEAD 2>$null)
if ($LASTEXITCODE -ne 0) { Fail "not a git repository" 2 }
if ($branch.Trim() -ne "main") { Fail ("not on main (current: " + $branch.Trim() + "); switch to main first") 2 }

if (-not $SkipFmt) {
    & cargo fmt --check
    if ($LASTEXITCODE -ne 0) { Fail "cargo fmt --check failed; run cargo fmt" 1 }
}
if (-not $SkipBuild) {
    Write-Output "hotpush: building release (cargo build --release --bin buffdeck)..."
    & cargo build --release --bin buffdeck
    if ($LASTEXITCODE -ne 0) { Fail "release build failed; main was not pushed" 1 }
    $exe = Join-Path $repo "target\release\buffdeck.exe"
    if (-not (Test-Path $exe)) { Fail "release binary missing after build" 1 }
    Write-Output ("hotpush: release binary " + $exe)
}

$dirty = & git status --porcelain
if ($dirty) {
    if (-not $Message) { Fail "working tree is dirty; pass -Message to commit" 2 }
    & git add -A
    if ($LASTEXITCODE -ne 0) { Fail "git add failed" 1 }
    & git commit -m $Message
    if ($LASTEXITCODE -ne 0) { Fail "git commit failed" 1 }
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
        } catch {
            Write-Output "hotpush: a2a notify could not run (push is fine; tell linux-buffy the sha)"
        }
    } else {
        Write-Output "hotpush: a2a hub not found; skipped notify"
    }
}
exit 0
