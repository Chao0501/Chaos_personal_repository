param([switch]$SkipTests)
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $cargo = Join-Path $HOME '.cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $cargo)) { $cargo = 'cargo' }

    & $cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed: $LASTEXITCODE" }

    if (-not $SkipTests) {
        & $cargo test --locked
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed: $LASTEXITCODE" }
    }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $exe = Join-Path $root 'target\release\island-hide-helper.exe'
    Copy-Item -LiteralPath $exe -Destination (Join-Path $dist 'island-hide-helper.exe') -Force
    Write-Host ''
    Write-Host ('Built: ' + (Join-Path $dist 'island-hide-helper.exe'))
    Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $dist 'island-hide-helper.exe') | Format-List
} finally {
    Pop-Location
}
