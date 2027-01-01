# Installs to a dedicated, owned directory. No services or elevation required.
[CmdletBinding()]
param(
    [string]$Prefix = (Join-Path $env:LOCALAPPDATA 'Programs'),
    [string]$Binary = (Join-Path $PSScriptRoot 'buffdeck.exe'),
    [switch]$Uninstall
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$names = @('buffdeck.exe', 'buffdeck-msg.cmd', 'install-windows.ps1')
$marker = '.buffdeck-install.json'
if (-not [IO.Path]::IsPathRooted($Prefix) -or $Prefix -notmatch '^[A-Za-z]:[\\/]') {
    throw 'Choose an absolute local installation prefix.'
}
$base = [IO.Path]::GetFullPath($Prefix)
$target = Join-Path $base 'BuffDeck'

function Assert-PlainPath([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing linked path: $Path"
    }
}

function Test-ManagedFolder([string]$Folder) {
    Assert-PlainPath $Folder
    $files = @(Get-ChildItem -LiteralPath $Folder -Force)
    if ($files.Count -ne 4) { throw "Unexpected files in $Folder. Nothing will be replaced." }
    foreach ($item in $files) {
        if ($item.PSIsContainer -or $item.Name -notin ($names + $marker)) { throw "Unexpected item: $($item.Name)" }
        Assert-PlainPath $item.FullName
    }
    $manifest = Get-Content -Raw -LiteralPath (Join-Path $Folder $marker) | ConvertFrom-Json
    if ($manifest.format -ne 'BuffDeck-user-v1') {throw 'Unrecognized installation.'}
    foreach ($name in $names) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $Folder $name) -Algorithm SHA256).Hash
        if ($hash -ne $manifest.hashes.$name) {throw "Modified file: $name. Back it up before changing this installation."}
    }
}

function Remove-InstallFiles([string]$Folder) {
    $full = [IO.Path]::GetFullPath($Folder)
    if ([IO.Path]::GetDirectoryName($full) -ne $base.TrimEnd('\') -and [IO.Path]::GetDirectoryName($full) -ne $base) {
        throw "Unexpected installation parent: $Folder"
    }
    Assert-PlainPath $full
    foreach ($name in $names + $marker) {
        $file = Join-Path $full $name
        if (Test-Path -LiteralPath $file -PathType Leaf) {
            Assert-PlainPath $file
            Remove-Item -LiteralPath $file -Force
        }
    }
    [IO.Directory]::Delete($full, $false)
}

$parent = [IO.DirectoryInfo]::new($base)
while ($null -ne $parent) {
    if ($parent.Exists) {Assert-PlainPath $parent.FullName}
    $parent = $parent.Parent
}
$exists = Test-Path -LiteralPath $target
if ($exists) {Test-ManagedFolder $target}
# Refuse while the installed app runs: Windows locks the exe, and a partial
# upgrade would leave a previous folder behind.
$running = @(Get-Process -Name 'buffdeck' -ErrorAction SilentlyContinue | Where-Object {
    try {
        $_.Path -and $_.Path.StartsWith($target + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)
    } catch { $false }
})
if ($running.Count -gt 0) {
    throw "Close BuffDeck (pid $((@($running | ForEach-Object { $_.Id })) -join ', ')) before installing or removing it."
}
if ($Uninstall) {
    if ($exists) {Remove-InstallFiles $target}
    Write-Output 'BuffDeck uninstalled. Profile data was left in place.'
    return
}
if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {throw 'Choose a buffdeck.exe file with -Binary.'}
Assert-PlainPath $Binary
[void][IO.Directory]::CreateDirectory($base)
$stage = Join-Path $base ('.buffdeck-stage-' + [guid]::NewGuid())
$previous = Join-Path $base ('.buffdeck-previous-' + [guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($stage)
try {
    Copy-Item -LiteralPath $Binary -Destination (Join-Path $stage 'buffdeck.exe')
    Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $stage 'install-windows.ps1')
    Set-Content -LiteralPath (Join-Path $stage 'buffdeck-msg.cmd') -Encoding Ascii -Value @('@echo off', '"%~dp0buffdeck.exe" msg %*')
    $hashes = @{}
    foreach ($name in $names) {
        $hashes[$name] = (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash
    }
    @{format='BuffDeck-user-v1'; hashes=$hashes} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $stage $marker) -Encoding Ascii
    Test-ManagedFolder $stage
    if ($exists) {[IO.Directory]::Move($target,$previous)}
    try {
        [IO.Directory]::Move($stage,$target)
    } catch {
        if ($exists) {[IO.Directory]::Move($previous,$target)}
        throw
    }
    if ($exists) {
        Test-ManagedFolder $previous
        Remove-InstallFiles $previous
    }
} finally {
    if (Test-Path -LiteralPath $stage) {Remove-InstallFiles $stage}
}
Write-Output "Installed BuffDeck in $target. Run buffdeck.exe when ready."
