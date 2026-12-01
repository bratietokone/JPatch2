# SPDX-License-Identifier: GPL-3.0-only
# Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
# Copyright (C) 2026 bratietokone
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

Write-Host "Проверка standalone-совместимости..."
$bytes = [System.IO.File]::ReadAllBytes($exe)
$ascii = [System.Text.Encoding]::ASCII.GetString($bytes).ToLowerInvariant()
$banned = @("processprng", "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll")
$hits = @($banned | Where-Object { $ascii.Contains($_) })
if ($hits.Count -gt 0) { throw "EXE содержит запрещённые внешние runtime/import зависимости: $($hits -join ', ')" }
Write-Host "Standalone legacy Windows import check: OK"

New-Item -ItemType Directory -Force -Path "dist" | Out-Null
Copy-Item $exe "dist\JPatch2.exe" -Force
Copy-Item "README.md" "dist\README.md" -Force
Copy-Item "CHANGELOG.md" "dist\CHANGELOG.md" -Force
Copy-Item "LICENSE" "dist\LICENSE" -Force
Copy-Item "LICENSE-EXCEPTION.md" "dist\LICENSE-EXCEPTION.md" -Force
Copy-Item "NOTICE.md" "dist\NOTICE.md" -Force
Copy-Item "CONTRIBUTING.md" "dist\CONTRIBUTING.md" -Force
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256 | Format-List | Out-File "dist\SHA256.txt"

Write-Host "Готово: dist\JPatch2.exe"
Get-FileHash "dist\JPatch2.exe" -Algorithm SHA256
