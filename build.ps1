$ErrorActionPreference = "Stop"

Write-Host "JPatch2 - release build"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust/Cargo не найден. Установите Rust stable."
}

rustup default stable
rustup target add x86_64-pc-windows-msvc

Write-Host "Проверка тестов..."
cargo test --release --target x86_64-pc-windows-msvc

Write-Host "Release-сборка..."
cargo build --release --target x86_64-pc-windows-msvc

$exe = "target\x86_64-pc-windows-msvc\release\JPatch2.exe"
if (-not (Test-Path $exe)) { throw "Сборка завершилась без $exe" }

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item $exe "dist\JPatch2.exe" -Force
Copy-Item "README.md" "dist\README.md" -Force
Copy-Item "CHANGELOG.md" "dist\CHANGELOG.md" -Force
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256 | Format-List | Out-File "dist\SHA256.txt"

Write-Host "Готово: dist\JPatch2.exe"
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256
