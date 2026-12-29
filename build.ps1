param([switch]$CoreOnly)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    New-Item -ItemType Directory -Force target | Out-Null
    rustc --edition 2024 --test src/physics.rs -o target/physics-tests.exe
    if ($LASTEXITCODE) {throw "Core compilation failed"}
    & ./target/physics-tests.exe
    if ($LASTEXITCODE) {throw "Core tests failed"}
    rustc --edition 2024 --test src/pending.rs -o target/pending-tests.exe
    if ($LASTEXITCODE) {throw "Pending compilation failed"}
    & ./target/pending-tests.exe
    if ($LASTEXITCODE) {throw "Pending tests failed"}
    if ($CoreOnly) {return}
    cargo horizon-mod build
    if ($LASTEXITCODE) {throw "Horizon build failed"}
    Get-ChildItem -Path . -Filter *.hmod -Recurse | Select-Object FullName,Length
} finally {
    Pop-Location
}
