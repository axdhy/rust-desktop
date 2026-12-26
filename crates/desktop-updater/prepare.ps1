# Run before Cargo resolves the client dependency graph.
$ErrorActionPreference = 'Stop'
if ($env:RUST_DESKTOP_FROZEN -eq '1') { return }
$client = & (Join-Path $PSScriptRoot 'client.ps1')
if ($env:RUST_DESKTOP_PREPARED -eq $client) { return }
$source = $env:RUST_DESKTOP_SOURCE
if (!$source -and (Get-Command git -ErrorAction SilentlyContinue)) {
    $source = git -C $client config --local --get rustDesktop.source 2>$null
    if ($LASTEXITCODE -gt 1) { throw 'Cannot read the project Git configuration' }
}
if (!$source) { return }
if ($source -notmatch '^[A-Za-z]:[\\/]' -or !(Test-Path -LiteralPath (Join-Path $source '.git'))) {
    throw 'rustDesktop.source must point to an absolute library checkout'
}
$sync = Join-Path $source 'desktop.py'
if (!(Test-Path -LiteralPath $sync -PathType Leaf)) { throw 'Missing desktop.py' }
$options = @()
if ($env:RUST_DESKTOP_ALLOW_MAJOR -eq '1') { $options += '--allow-major' }
& py -3 -B $sync sync $client @options
if ($LASTEXITCODE -ne 0) { throw 'rust-desktop sync failed' }
