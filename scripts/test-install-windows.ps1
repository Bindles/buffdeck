# Isolated lifecycle checks. Never execute the fixture executable.
$ErrorActionPreference = 'Stop'
$install = Join-Path $PSScriptRoot 'install-windows.ps1'
$root = Join-Path ([IO.Path]::GetTempPath()) ('buffdeck-install-test-' + [guid]::NewGuid())
$prefix = Join-Path $root 'User programs'
$app = Join-Path $prefix 'BuffDeck'
$bin = Join-Path $root 'fixture.exe'
$installed = Join-Path $app 'buffdeck.exe'
$extra = Join-Path $app 'unrelated.txt'
[void][IO.Directory]::CreateDirectory($root)
function Assert-InstallRefusal([scriptblock]$Action) {
    try { & $Action } catch { return }
    throw 'Expected an install refusal'
}
try {
    Set-Content -LiteralPath $bin -Value 'one' -Encoding ascii
    & $install -Prefix $prefix -Binary $bin
    if ((Get-Content -LiteralPath $installed) -ne 'one') { throw 'Install failed' }
    Set-Content -LiteralPath $bin -Value 'two' -Encoding ascii
    & $install -Prefix $prefix -Binary $bin
    if ((Get-Content -LiteralPath $installed) -ne 'two') { throw 'Upgrade failed' }
    Set-Content -LiteralPath $extra -Value 'keep'
    Assert-InstallRefusal { & $install -Prefix $prefix -Uninstall }
    Assert-InstallRefusal { & $install -Prefix $prefix -Binary $bin }
    if ((Get-Content -LiteralPath $extra) -ne 'keep') { throw 'Unexpected data loss' }
    Remove-Item -LiteralPath $extra
    Set-Content -LiteralPath $installed -Value 'edited'
    Assert-InstallRefusal { & $install -Prefix $prefix -Uninstall }
    Copy-Item -LiteralPath $bin -Destination $installed -Force
    & $install -Prefix $prefix -Uninstall
    & $install -Prefix $prefix -Uninstall
    if (Test-Path -LiteralPath $app) { throw 'Uninstall failed' }
    [void][IO.Directory]::CreateDirectory($app)
    Set-Content -LiteralPath $extra -Value 'keep'
    Assert-InstallRefusal { & $install -Prefix $prefix -Binary $bin }
    if ((Get-Content -LiteralPath $extra) -ne 'keep') { throw 'Unrelated folder changed' }
    Write-Output 'PASS install, upgrade, extra files, edited files, uninstall, repeat uninstall, unrelated folder'
} finally {
    $resolved = (Resolve-Path -LiteralPath $root).Path
    if ($resolved -eq $root -and [IO.Path]::GetFileName($resolved) -match '^buffdeck-install-test-[a-f0-9-]{36}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
