$ErrorActionPreference = "Stop"

Write-Host "JPatch2 - release build (Rust 1.76.0 legacy Windows baseline)"

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust/Cargo не найден. Установите rustup."
}

rustup toolchain install 1.76.0 --profile minimal
rustup target add x86_64-pc-windows-msvc --toolchain 1.76.0

Write-Host "Проверка тестов..."
cargo +1.76.0 test --release --target x86_64-pc-windows-msvc

Write-Host "Release-сборка..."
cargo +1.76.0 build --release --target x86_64-pc-windows-msvc

$exe = "target\x86_64-pc-windows-msvc\release\JPatch2.exe"
if (-not (Test-Path $exe)) { throw "Сборка завершилась без $exe" }

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item $exe "dist\JPatch2.exe" -Force
Copy-Item "README.md" "dist\README.md" -Force
Copy-Item "CHANGELOG.md" "dist\CHANGELOG.md" -Force
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256 | Format-List | Out-File "dist\SHA256.txt"

Write-Host "Готово: dist\JPatch2.exe"
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256
