from pathlib import Path


def replace_once(path: str, old: str, new: str):
    p = Path(path)
    text = p.read_text(encoding="utf-8")
    if old not in text:
        raise SystemExit(f"Expected text not found in {path}: {old}")
    p.write_text(text.replace(old, new, 1), encoding="utf-8")

# GUI text and button order.
replace_once(
    "src/gui_v3.rs",
    'set_text(ACTION_STATUS, "LAST_UPDATE не определён.\\r\\nВключите --force для установки.");',
    'set_text(ACTION_STATUS, "Установленный патч не определён.\\r\\nВключите принудительную установку.");',
)
replace_once(
    "src/gui_v3.rs",
    'move_window(CLI_HELP, RectI { x: cli_x, y: action.y + s(80), w: cli_w, h: s(27) });\n    move_window(FORCE_HELP, RectI { x: help_x, y: action.y + s(80), w: help_w, h: s(27) });',
    'move_window(FORCE_HELP, RectI { x: cli_x, y: action.y + s(80), w: help_w, h: s(27) });\n    move_window(CLI_HELP, RectI { x: help_x - s(16), y: action.y + s(80), w: cli_w, h: s(27) });',
)
replace_once(
    "src/gui_v3.rs",
    '"--force разрешает продолжить установку, если LAST_UPDATE отсутствует или некорректен, а также если выбранный патч не новее установленного.\\n\\nЕсли run.ini или LAST_UPDATE отсутствует/некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\\n\\nРезервная копия и её обязательная проверка при --force не отключаются."',
    '"Принудительная установка разрешает продолжить, если установленный патч не определён: run.ini, секция [common] или LAST_UPDATE отсутствуют либо LAST_UPDATE невозможно разобрать. Также она разрешает установить патч, который не новее текущего.\\n\\nЕсли run.ini или LAST_UPDATE отсутствует или некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\\n\\nРезервная копия и её обязательная проверка при принудительной установке не отключаются.\\n\\nВ командной строке этому режиму соответствует параметр --force."',
)

# Version bump.
replace_once("Cargo.toml", 'version = "2.1.4"', 'version = "2.1.5"')
for old, new in [
    ('version="2.1.4.0"', 'version="2.1.5.0"'),
    ('res.set("FileVersion", "2.1.4.0");', 'res.set("FileVersion", "2.1.5.0");'),
    ('res.set("ProductVersion", "2.1.4.0");', 'res.set("ProductVersion", "2.1.5.0");'),
]:
    replace_once("build.rs", old, new)

# README.
replace_once("README.md", 'Текущая версия: **2.1.4**.', 'Текущая версия: **2.1.5**.')
replace_once(
    "README.md",
    '### Интерфейс 2.1.3',
    '### Интерфейс 2.1.5\n\nВ 2.1.5 формулировки принудительной установки приведены к терминологии GUI: если текущий патч не удалось определить, панель действий показывает «Установленный патч не определён. Включите принудительную установку». Справка по кнопке `?` использует те же термины, а кнопки `?` и `CLI` поменяны местами.\n\n### Интерфейс 2.1.3',
)
replace_once("README.md", 'Для выпуска 2.1.4 после проверки:', 'Для выпуска 2.1.5 после проверки:')
replace_once("README.md", 'git tag v2.1.4', 'git tag v2.1.5')
replace_once("README.md", 'git push origin v2.1.4', 'git push origin v2.1.5')
replace_once("README.md", 'Release `JPatch2 2.1.4`.', 'Release `JPatch2 2.1.5`.')

# Changelog.
p = Path("CHANGELOG.md")
text = p.read_text(encoding="utf-8")
marker = "## 2.1.4 — 2026-10-12"
if marker not in text:
    raise SystemExit("2.1.4 changelog marker not found")
entry = """## 2.1.5 — 2026-10-12\n\n### Интерфейс\n\n- При неопределённом текущем патче статус изменён на «Установленный патч не определён. Включите принудительную установку».\n- Справка по кнопке `?` использует термин «Принудительная установка» и отдельно поясняет соответствие CLI-параметру `--force`.\n- Кнопки `?` и `CLI` поменяны местами.\n\n"""
p.write_text(text.replace(marker, entry + marker, 1), encoding="utf-8")

print("JPatch2 2.1.5 changes applied")
