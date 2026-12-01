# Лицензирование и выпуск JPatch2

Собственные материалы проекта распространяются под GPL-3.0-only, начиная с v2.4.9.
Copyright (C) 2026 bratietokone. Сторонние материалы сохраняют свои лицензии.

## Проверка и комплект релиза

Сборка приложения остаётся на Rust 1.76.0, Windows x64 MSVC.
Отдельный инструмент на Python 3.11+ использует стабильный Cargo только
для выгрузки зависимостей: `python scripts/release_licenses.py`.
Выполнять из чистого Git checkout. Он:
- сверяет все пакеты Cargo.lock и контрольные суммы с cargo vendor --locked;
- проверяет SPDX-выражения из поставляемых Cargo.toml по консервативному
  списку разрешённых лицензий (AND/OR, известное исключение LLVM);
- отклоняет нераспознанные или неразрешённые выражения и отсутствующие уведомления;
- собирает оригинальные файлы лицензий/NOTICE/COPYRIGHT и тексты Rust 1.76.0;
- архивирует исходный код данного Git commit и локальные зависимости в JPatch2-source.zip.

CI публикует EXE, LICENSE, LICENSE-EXCEPTION.md, NOTICE.md, THIRD_PARTY_LICENSES.txt,
JPatch2-source.zip и контрольные суммы. Ссылки на сайте указывают на
конкретный GitHub Release, а не изменяемую ветку main.
На сайте не требуется хранить копию бинарника или большого архива.
Инструмент проверки — не зависимость JPatch2. Автоматическая проверка
не заменяет проверку отдельных файлов, прав на графику и условий
распространения системных библиотек/статического MSVC CRT.

## Microsoft CRT

JPatch2 собирается с `+crt-static` для Windows MSVC; параметры сборки
не меняются. Дополнительное разрешение по разделу 7 GPLv3 в
[LICENSE-EXCEPTION.md](../LICENSE-EXCEPTION.md) касается только необходимых
release-компонентов Microsoft CRT, включая VCRuntime и UCRT.
Оно не распространяется на произвольные проприетарные библиотеки.

SPDX-заголовки и поле Cargo `license` указывают базовую лицензию
GPL-3.0-only; отдельное разрешение указано в уведомлениях исходных файлов
и метаданных Cargo. Пользовательские SPDX-идентификаторы исключений не
выдумываются. LICENSE содержит неизменённый текст GPLv3.

Перед распространением сборки издатель должен убедиться в наличии права
использования конкретного MSVC toolset и Windows SDK и права распространять
встроенный объектный код CRT в соответствии с их условиями. Проверка
Rust-пакетов не подтверждает права на инструментарий Microsoft.
Не распространяются отдельные Microsoft .lib/.dll или их исходники.
Официальные справочные материалы:

- https://www.gnu.org/licenses/gpl-3.0.html (разделы 1 и 7)
- https://www.gnu.org/licenses/gpl-faq.html#GPLIncompatibleLibs
- https://visualstudio.microsoft.com/license-terms/
- https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution
- https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution
- https://learn.microsoft.com/en-us/cpp/c-runtime-library/crt-library-features

## Старые материалы

В предыдущих релизах (v2.4.8, v2.4.7, v2.4.6, v2.1.5, v2.1.0)
могут оставаться бинарники с принадлежащей Jupiter иконкой.
Старые скриншоты v2.4.7 и старый EXE удалены из актуального дерева;
история Git и прежние релизы не изменены. Владелец проекта должен
отдельно урегулировать права на их распространение либо прекратить
распространение этих материалов. Не переписывать историю и не переносить
GPLv3 на чужие ресурсы автоматически. Новые скриншоты можно разместить
после проверки их содержимого.

## Справка

- GPLv3: https://www.gnu.org/licenses/gpl-3.0.html (разделы 1, 4–6)
- Rust 1.76.0: https://github.com/rust-lang/rust/tree/1.76.0
- Cargo vendor: https://doc.rust-lang.org/cargo/commands/cargo-vendor.html
