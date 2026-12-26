[CmdletBinding(DefaultParameterSetName='Normal')]
param(
    [Parameter(ParameterSetName='Frozen')][switch]$Frozen,
    [Parameter(ParameterSetName='Major')][switch]$AllowMajor,
    [Parameter(Mandatory)][scriptblock]$Build
)

$ErrorActionPreference = 'Stop'
$client = & (Join-Path $PSScriptRoot 'client.ps1')
$previousFrozen = $env:RUST_DESKTOP_FROZEN
$previousMajor = $env:RUST_DESKTOP_ALLOW_MAJOR
$previousPrepared = $env:RUST_DESKTOP_PREPARED
try {
    if ($Frozen) {
        # Use the committed dependency, regardless of the developer's local source.
        $files = @('vendor/rust-desktop', 'desktop-version.json', 'Cargo.lock')
        git -C $client ls-files --error-unmatch -- vendor/rust-desktop/Cargo.toml desktop-version.json Cargo.lock | Out-Null
        if ($LASTEXITCODE) { throw 'Frozen builds require a committed desktop snapshot.' }
        $changes = git -C $client status --porcelain --untracked-files=all -- @files
        if ($LASTEXITCODE -or $changes) { throw 'Frozen build refused: vendor, version record or Cargo.lock differs from HEAD.' }
        $env:RUST_DESKTOP_FROZEN = '1'
    } elseif ($AllowMajor) {
        $env:RUST_DESKTOP_ALLOW_MAJOR = '1'
    }
    if (!$Frozen) {
        & (Join-Path $PSScriptRoot 'prepare.ps1')
        $env:RUST_DESKTOP_PREPARED = $client
    }
    & $Build
} finally {
    $env:RUST_DESKTOP_PREPARED = $previousPrepared
    $env:RUST_DESKTOP_FROZEN = $previousFrozen
    $env:RUST_DESKTOP_ALLOW_MAJOR = $previousMajor
}
