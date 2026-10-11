$ErrorActionPreference = "Stop"

Write-Host "JPatch2 2.0.0 - release build"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust/Cargo не найден. Установите Rust stable: https://rustup.rs/"
}

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if (-not $vs) {
        Write-Warning "Visual Studio C++ Build Tools не обнаружены. Для MSVC-сборки они необходимы."
    }
}

rustup default stable
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc

$exe = "target\x86_64-pc-windows-msvc\release\JPatch2.exe"
if (-not (Test-Path $exe)) { throw "Сборка завершилась без $exe" }

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item $exe "dist\JPatch2.exe" -Force
Write-Host "Готово: dist\JPatch2.exe"
