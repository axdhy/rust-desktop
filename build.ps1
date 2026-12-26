[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --workspace --release --locked
    if ($LASTEXITCODE) { throw 'rust-desktop build failed' }
} finally {
    Pop-Location
}
