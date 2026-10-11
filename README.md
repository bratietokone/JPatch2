# JPatch2 2.0.0

Новая реализация установщика обновлений Jupiter на Rust.

## Что делает

- Работает только с актуальной структурой Jupiter: `BIN`, `PROJECT`, `config`.
- Дополнительно проверяет `BIN\domino8.exe` и показывает его File Version.
- Установленная дата обновления берется из `BIN\run.ini`, `[common] LAST_UPDATE`.
- Имя патча должно содержать `JUPITER YYYY-MM-DD HH-MM`.
- Перед обновлением завершает процессы `Domino8`, `run`, `chp`, `SWPlayer`.
- Завершает остальные RDP-сессии через `query user` / `logoff`, не трогая текущую сессию.
- Создает backup `Jupiter - удалить после YYYY-MM-DD.zip` прямо в директории `JUPITER`.
- В backup входят `BIN`, `PROJECT`, `config`.
- Backup обязательно повторно открывается и полностью читается; проверяются наличие трех корневых каталогов и CRC/чтение всех файлов.
- Если backup не прошел проверку, обновление не начинается.
- ZIP-патчи поддерживают UTF-8 и старые имена в CP866.
- После успешной распаковки обновляется `LAST_UPDATE` датой из имени патча.
- Последний лог: `Log\JPatch2.log` рядом с `JPatch2.exe`; при новой установке перезаписывается.

## --force

`--force` разрешает продолжить, если `run.ini`/`[common]`/`LAST_UPDATE` отсутствует или значение невозможно распарсить. В таком случае JPatch2 **не создает и не исправляет** `run.ini` после установки.

`--force` также разрешает установку патча, дата которого не новее текущего `LAST_UPDATE`.

`--force` **не отключает backup и его обязательную проверку**.

## GUI

Запустите:

```text
JPatch2.exe
```

Выберите директорию `JUPITER`, ZIP обновления и нажмите `УСТАНОВИТЬ`.

## CLI

```powershell
JPatch2.exe --target "C:\JP_11.7\JUPITER" --patch "D:\Updates\JUPITER 2026-10-11 12-00.zip"
```

Принудительно:

```powershell
JPatch2.exe --target "C:\JP_11.7\JUPITER" --patch "D:\Updates\JUPITER 2026-10-11 12-00.zip" --force
```

Коды выхода: `0` — успех, `2` — ошибка параметров, `10` — ошибка обновления.

## Сборка

На Windows установите:

1. Rust stable (`rustup`).
2. Visual Studio Build Tools 2022, workload **Desktop development with C++**.

Затем из PowerShell:

```powershell
.\build.ps1
```

Готовый файл появится как `dist\JPatch2.exe`.

## GitHub Actions

В проект включен `.github/workflows/build-windows.yml`. Push в `main`, тег `v*` или ручной запуск workflow **Build JPatch2 Windows** собирает Windows x64 release и публикует artifact `JPatch2-Windows-x64` с `JPatch2.exe` и `SHA256.txt`.
