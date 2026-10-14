from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(path: Path, old: str, new: str, label: str) -> None:
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


# Version.
replace_once(ROOT / "Cargo.toml", 'version = "2.4.2"', 'version = "2.4.3"', "Cargo.toml version")
replace_once(
    ROOT / "Cargo.lock",
    'name = "jpatch2"\nversion = "2.4.2"',
    'name = "jpatch2"\nversion = "2.4.3"',
    "Cargo.lock root package version",
)
replace_once(ROOT / "build.rs", 'version="2.4.2.0"', 'version="2.4.3.0"', "manifest version")
replace_once(ROOT / "build.rs", 'res.set("FileVersion", "2.4.2.0");', 'res.set("FileVersion", "2.4.3.0");', "file version")
replace_once(ROOT / "build.rs", 'res.set("ProductVersion", "2.4.2.0");', 'res.set("ProductVersion", "2.4.3.0");', "product version")

# Force static MSVC CRT for the Windows target in every cargo invocation, including CI and build.ps1.
config = ROOT / ".cargo" / "config.toml"
config.parent.mkdir(parents=True, exist_ok=True)
config.write_text(
    '[target.x86_64-pc-windows-msvc]\n'
    'rustflags = ["-C", "target-feature=+crt-static"]\n',
    encoding="utf-8",
)

# Strengthen CI import check.
workflow = ROOT / ".github" / "workflows" / "build-windows.yml"
text = workflow.read_text(encoding="utf-8")
old = '''      - name: Verify legacy Windows imports\n        shell: pwsh\n        run: |\n          $exe = "target\\x86_64-pc-windows-msvc\\release\\JPatch2.exe"\n          python -c "import pathlib,sys; data=pathlib.Path(r'$exe').read_bytes(); sys.exit(1 if b'ProcessPrng' in data else 0)"\n          if ($LASTEXITCODE -ne 0) {\n            throw "Несовместимый импорт ProcessPrng обнаружен в JPatch2.exe"\n          }\n          Write-Host "Legacy Windows import check: ProcessPrng not found"\n'''
new = '''      - name: Verify standalone legacy Windows imports\n        shell: pwsh\n        run: |\n          $exe = "target\\x86_64-pc-windows-msvc\\release\\JPatch2.exe"\n          @'\nimport pathlib, sys\npath = pathlib.Path(r"target\\x86_64-pc-windows-msvc\\release\\JPatch2.exe")\ndata = path.read_bytes().lower()\nbanned = [\n    b"processprng",\n    b"vcruntime140.dll",\n    b"vcruntime140_1.dll",\n    b"msvcp140.dll",\n    b"msvcp140_1.dll",\n    b"msvcp140_2.dll",\n]\nhits = [item.decode("ascii") for item in banned if item in data]\nif hits:\n    print("Forbidden runtime/import markers: " + ", ".join(hits))\n    sys.exit(1)\nprint("Standalone legacy Windows import check: OK")\n'@ | python -\n          if ($LASTEXITCODE -ne 0) {\n            throw "JPatch2.exe содержит несовместимый импорт или внешнюю зависимость MSVC Runtime"\n          }\n'''
if old not in text:
    raise RuntimeError("build-windows legacy import step not found")
workflow.write_text(text.replace(old, new, 1), encoding="utf-8")

# Local build gets the same verification.
build = ROOT / "build.ps1"
text = build.read_text(encoding="utf-8")
old = '''$exe = "target\\x86_64-pc-windows-msvc\\release\\JPatch2.exe"\nif (-not (Test-Path $exe)) { throw "Сборка завершилась без $exe" }\n\nNew-Item -ItemType Directory -Force -Path "dist" | Out-Null\n'''
new = '''$exe = "target\\x86_64-pc-windows-msvc\\release\\JPatch2.exe"\nif (-not (Test-Path $exe)) { throw "Сборка завершилась без $exe" }\n\nWrite-Host "Проверка standalone-совместимости..."\n$bytes = [System.IO.File]::ReadAllBytes($exe)\n$ascii = [System.Text.Encoding]::ASCII.GetString($bytes).ToLowerInvariant()\n$banned = @("processprng", "vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "msvcp140_1.dll", "msvcp140_2.dll")\n$hits = @($banned | Where-Object { $ascii.Contains($_) })\nif ($hits.Count -gt 0) { throw "EXE содержит запрещённые внешние runtime/import зависимости: $($hits -join ', ')" }\nWrite-Host "Standalone legacy Windows import check: OK"\n\nNew-Item -ItemType Directory -Force -Path "dist" | Out-Null\n'''
if old not in text:
    raise RuntimeError("build.ps1 insertion point not found")
build.write_text(text.replace(old, new, 1), encoding="utf-8")

# Documentation.
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
text = text.replace("Текущая версия: **2.4.2**.", "Текущая версия: **2.4.3**.", 1)
old = '''Официальные сборки JPatch2 фиксированы на Rust 1.76.0 и target `x86_64-pc-windows-msvc`. Это сохраняет старый Windows baseline и не добавляет импорт `bcryptprimitives.dll!ProcessPrng`, из-за которого современные Rust-сборки не запускаются на части старых Windows / Windows Server.\n\nCI отдельно проверяет готовый EXE и отклоняет сборку, если в бинарнике появляется `ProcessPrng`.'''
new = '''Официальные сборки JPatch2 фиксированы на Rust 1.76.0 и target `x86_64-pc-windows-msvc`. Это сохраняет старый Windows baseline и не добавляет импорт `bcryptprimitives.dll!ProcessPrng`, из-за которого современные Rust-сборки не запускаются на части старых Windows / Windows Server.\n\nMSVC CRT линкуется **статически** (`+crt-static`), поэтому на целевой машине не требуется отдельно устанавливать Microsoft Visual C++ Redistributable и наличие `VCRUNTIME140.dll` / `MSVCP140.dll` не является условием запуска JPatch2.\n\nCI отдельно проверяет готовый EXE и отклоняет сборку, если в бинарнике появляется `ProcessPrng` или внешняя зависимость от `VCRUNTIME140*.dll` / `MSVCP140*.dll`.'''
if old not in text:
    raise RuntimeError("README compatibility block not found")
readme.write_text(text.replace(old, new, 1), encoding="utf-8")

changelog = ROOT / "CHANGELOG.md"
text = changelog.read_text(encoding="utf-8")
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
section = '''## 2.4.3 — 2026-10-14\n\n### Автономный запуск на Windows\n\n- Исправлена сборка, из-за которой JPatch2 2.4.2 мог требовать отсутствующий на старом сервере `VCRUNTIME140.dll`.\n- Для `x86_64-pc-windows-msvc` включена статическая линковка MSVC CRT (`+crt-static`); установка Microsoft Visual C++ Redistributable для запуска JPatch2 не требуется.\n- CI и локальный `build.ps1` теперь отклоняют EXE, если в нём обнаруживаются `VCRUNTIME140*.dll`, `MSVCP140*.dll` или несовместимый `ProcessPrng`.\n\n'''
if marker not in text:
    raise RuntimeError("CHANGELOG marker not found")
changelog.write_text(text.replace(marker, marker + section, 1), encoding="utf-8")
