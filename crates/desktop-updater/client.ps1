$ErrorActionPreference = 'Stop'
$dir = Get-Item -LiteralPath $PSScriptRoot
while ($dir) {
    if ($dir.Name -eq 'rust-desktop' -and $dir.Parent -and $dir.Parent.Name -eq 'vendor') {
        $root = $dir.Parent.Parent.FullName
        foreach ($file in 'Cargo.toml', 'tauri.conf.json') {
            if (!(Test-Path -LiteralPath (Join-Path $root $file) -PathType Leaf)) {
                throw "Missing client file: $file"
            }
        }
        return $root
    }
    $dir = $dir.Parent
}
throw 'Expected an installed vendor/rust-desktop snapshot in the client.'
