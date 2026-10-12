$ErrorActionPreference = 'Stop'

$readme = Get-Content 'README.md' -Raw
$readme = $readme.Replace('Текущая версия: **2.3.0**.', 'Текущая версия: **2.3.1**.')
$marker = "## GUI"
$section = @'
## Совместимость со старыми Windows

Официальные сборки JPatch2 фиксированы на Rust 1.76.0 и target `x86_64-pc-windows-msvc`. Это сохраняет старый Windows baseline и не добавляет импорт `bcryptprimitives.dll!ProcessPrng`, из-за которого современные Rust-сборки не запускаются на части старых Windows / Windows Server.

CI отдельно проверяет готовый EXE и отклоняет сборку, если в бинарнике появляется `ProcessPrng`.

'@
if (-not $readme.Contains($section.Trim())) {
    $readme = $readme.Replace($marker, $section + $marker)
}
$readme = $readme.Replace('1. Rust stable;', '1. Rust 1.76.0 через rustup (build.ps1 устанавливает нужный toolchain автоматически);')
Set-Content 'README.md' -Value $readme -Encoding UTF8

$changelog = Get-Content 'CHANGELOG.md' -Raw
$header = "# Changelog`r`n`r`nВсе заметные изменения JPatch2 фиксируются в этом файле.`r`n`r`n"
$entry = @'
## 2.3.1 — 2026-10-12

### Совместимость Windows

- Исправлен запуск на старых Windows / Windows Server с ошибкой `ProcessPrng` в `bcryptprimitives.dll`.
- Windows x64 сборка зафиксирована на Rust 1.76.0 — последнем baseline до появления обязательного импорта `ProcessPrng` в Rust std и до повышения минимальной версии обычного Windows target.
- `build.ps1` также использует Rust 1.76.0, чтобы локальная сборка не отличалась по системным требованиям от CI.
- В CI добавлена автоматическая проверка готового EXE: сборка завершается ошибкой, если бинарник содержит `ProcessPrng`.

'@
if (-not $changelog.Contains('## 2.3.1 — 2026-10-12')) {
    $body = $changelog.Substring($header.Length)
    $changelog = $header + $entry + $body
}
Set-Content 'CHANGELOG.md' -Value $changelog -Encoding UTF8
