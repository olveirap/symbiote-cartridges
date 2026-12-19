param(
    [switch]$ScaffoldMissing,
    [switch]$Check,
    [switch]$Local
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if ($Local) {
    $SrcRoot = Join-Path $RepoRoot "local_cartridges\src"
    $OutRoot = Join-Path $RepoRoot "local_cartridges\dist"
    if (-not (Test-Path $SrcRoot)) {
        Write-Output "No local private cartridges found at '$SrcRoot'; skipping."
        exit 0
    }
} else {
    $SrcRoot = Join-Path $RepoRoot "cartridges_src"
    $OutRoot = Join-Path $RepoRoot "cartridges"
}

if (-not (Test-Path $OutRoot)) {
    New-Item -ItemType Directory -Path $OutRoot | Out-Null
}

cargo build --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$Dirs = Get-ChildItem -Path $SrcRoot -Directory | Sort-Object Name | Where-Object { Test-Path (Join-Path $_.FullName "manifest.yaml") }
if (-not $Dirs) {
    Write-Error "No cartridge manifests found under '$SrcRoot'"
    exit 1
}

foreach ($Dir in $Dirs) {
    $Id = $Dir.Name
    $OutSymcart = Join-Path $OutRoot "$Id.symcart"
    Write-Output "=== Processing cartridge: $Id ==="

    if ($ScaffoldMissing) {
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- init-assets $Dir.FullName
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    if ($Check) {
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- validate $Dir.FullName
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- build $Dir.FullName -o $OutSymcart --check
    } else {
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- validate (Join-Path $Dir.FullName "manifest.yaml")
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- build $Dir.FullName -o $OutSymcart
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- validate $Dir.FullName
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    cargo run --quiet --manifest-path (Join-Path $RepoRoot "Cargo.toml") -p symcart_builder --bin symcart_tool --locked -- validate $OutSymcart
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
