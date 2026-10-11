from pathlib import Path

ROOT = Path('.')

def replace_required(text: str, old: str, new: str, label: str) -> str:
    if old not in text:
        if new in text:
            return text
        raise SystemExit(f'Missing expected fragment for {label}')
    return text.replace(old, new)

p = ROOT / 'src' / 'gui_v3.rs'
s = p.read_text(encoding='utf-8')
if 'JPatch2MainWindowV213' not in s:
    s = replace_required(s, 'const ID_CLEAR_LOG: usize = 1008;\n', 'const ID_CLEAR_LOG: usize = 1008;\nconst ID_CLI_HELP: usize = 1009;\n', 'CLI id')
    s = replace_required(s, 'static mut FORCE_HELP: HWND = null_mut();\n', 'static mut FORCE_HELP: HWND = null_mut();\nstatic mut CLI_HELP: HWND = null_mut();\n', 'CLI handle')
    s = replace_required(s, 'let action_w = sc(280);\n    let top_h = sc(174);', 'let action_w = sc(300);\n    let top_h = sc(188);', 'top layout')
    needle = '''unsafe fn outer_size_for_client(client_w: i32, client_h: i32) -> (i32, i32) {\n    outer_size_for_client_with_style(client_w, client_h, WS_OVERLAPPEDWINDOW, 0)\n}\n'''
    helper = needle + '''unsafe fn centered_work_area_position(width: i32, height: i32) -> (i32, i32) {\n    let mut work: RECT = zeroed();\n    if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0) != 0 {\n        let work_w = work.right - work.left;\n        let work_h = work.bottom - work.top;\n        (work.left + ((work_w - width) / 2).max(0), work.top + ((work_h - height) / 2).max(0))\n    } else {\n        let screen_w = GetSystemMetrics(SM_CXSCREEN);\n        let screen_h = GetSystemMetrics(SM_CYSCREEN);\n        (((screen_w - width) / 2).max(0), ((screen_h - height) / 2).max(0))\n    }\n}\n'''
    s = replace_required(s, needle, helper, 'window centering helper')
    s = s.replace('set_text(ACTION_STATUS, "LAST_UPDATE не определён — включите --force");', 'set_text(ACTION_STATUS, "LAST_UPDATE не определён.\\r\\nВключите --force для установки.");')
    s = s.replace('set_text(ACTION_STATUS, "Выберите корректную установку Jupiter и ZIP-патч");', 'set_text(ACTION_STATUS, "Выберите установку Jupiter\\r\\nи ZIP-патч.");')
    s = s.replace('set_text(ACTION_STATUS, &format!("Найдено установок Jupiter: {} — выберите нужную вручную", n));', 'set_text(ACTION_STATUS, &format!("Найдено установок Jupiter: {}.\\r\\nВыберите нужную вручную.", n));')
    s = s.replace('set_text(TARGET_UPDATE_VALUE, "не определено — потребуется --force");', 'set_text(TARGET_UPDATE_VALUE, "не определён");')
    old = '''    move_window(INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(20), w: action.w - s(36), h: s(48) });\n    move_window(FORCE_CHECK, RectI { x: action.x + s(18), y: action.y + s(82), w: action.w - s(70), h: s(27) });\n    move_window(FORCE_HELP, RectI { x: action.right() - s(44), y: action.y + s(80), w: s(26), h: s(27) });\n    move_window(ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(122), w: action.w - s(36), h: s(35) });\n'''
    new = '''    move_window(INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(20), w: action.w - s(36), h: s(48) });\n    let help_w = s(26);\n    let cli_w = s(42);\n    let help_x = action.right() - s(18) - help_w;\n    let cli_x = help_x - s(8) - cli_w;\n    let force_x = action.x + s(18);\n    move_window(FORCE_CHECK, RectI { x: force_x, y: action.y + s(82), w: (cli_x - s(8) - force_x).max(s(170)), h: s(27) });\n    move_window(CLI_HELP, RectI { x: cli_x, y: action.y + s(80), w: cli_w, h: s(27) });\n    move_window(FORCE_HELP, RectI { x: help_x, y: action.y + s(80), w: help_w, h: s(27) });\n    move_window(ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(120), w: action.w - s(36), h: s(54) });\n'''
    s = replace_required(s, old, new, 'action controls layout')
    s = replace_required(s, '    let key_w = s(150);\n    let line_h = s(25);\n', '    let left_key_w = s(164);\n    let right_key_w = s(150);\n    let line_h = s(25);\n', 'info key widths')
    pairs = [
        ('w: key_w, h: line_h });\n    move_window(TARGET_VERSION_VALUE, RectI { x: left_x + key_w, y: info_top + s(58), w: left_w - key_w, h: line_h });','w: left_key_w, h: line_h });\n    move_window(TARGET_VERSION_VALUE, RectI { x: left_x + left_key_w, y: info_top + s(58), w: left_w - left_key_w, h: line_h });'),
        ('w: key_w, h: line_h });\n    move_window(TARGET_UPDATE_VALUE, RectI { x: left_x + key_w, y: info_top + s(83), w: left_w - key_w, h: line_h });','w: left_key_w, h: line_h });\n    move_window(TARGET_UPDATE_VALUE, RectI { x: left_x + left_key_w, y: info_top + s(83), w: left_w - left_key_w, h: line_h });'),
        ('w: key_w, h: line_h });\n    move_window(TARGET_STRUCTURE_VALUE, RectI { x: left_x + key_w, y: info_top + s(108), w: left_w - key_w, h: line_h });','w: left_key_w, h: line_h });\n    move_window(TARGET_STRUCTURE_VALUE, RectI { x: left_x + left_key_w, y: info_top + s(108), w: left_w - left_key_w, h: line_h });'),
        ('w: key_w, h: line_h });\n    move_window(PATCH_NAME_VALUE, RectI { x: right_x + key_w, y: info_top + s(58), w: right_w - key_w, h: line_h });','w: right_key_w, h: line_h });\n    move_window(PATCH_NAME_VALUE, RectI { x: right_x + right_key_w, y: info_top + s(58), w: right_w - right_key_w, h: line_h });'),
        ('w: key_w, h: line_h });\n    move_window(PATCH_DATE_VALUE, RectI { x: right_x + key_w, y: info_top + s(83), w: right_w - key_w, h: line_h });','w: right_key_w, h: line_h });\n    move_window(PATCH_DATE_VALUE, RectI { x: right_x + right_key_w, y: info_top + s(83), w: right_w - right_key_w, h: line_h });'),
        ('w: key_w, h: line_h });\n    move_window(PATCH_SIZE_VALUE, RectI { x: right_x + key_w, y: info_top + s(108), w: right_w - key_w, h: line_h });','w: right_key_w, h: line_h });\n    move_window(PATCH_SIZE_VALUE, RectI { x: right_x + right_key_w, y: info_top + s(108), w: right_w - right_key_w, h: line_h });'),
    ]
    for a, b in pairs:
        s = replace_required(s, a, b, 'info row width')
    s = replace_required(s, 'FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_FORCE_HELP);\n    ACTION_STATUS = make_static(hwnd, "Выберите корректную установку Jupiter и ZIP-патч", SS_ENDELLIPSIS);', 'CLI_HELP = make_control_ex(0, "BUTTON", "CLI", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_CLI_HELP);\n    FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_FORCE_HELP);\n    ACTION_STATUS = make_static(hwnd, "Выберите установку Jupiter\\r\\nи ZIP-патч.", SS_LEFT);', 'create CLI/status')
    s = s.replace('TARGET_UPDATE_KEY = make_static(hwnd, "Последнее", 0);', 'TARGET_UPDATE_KEY = make_static(hwnd, "Установленный патч", 0);')
    s = s.replace('EnableWindow(FORCE_HELP, enabled);\n    EnableWindow(CLEAR_LOG_BUTTON, enabled);', 'EnableWindow(FORCE_HELP, enabled);\n    EnableWindow(CLI_HELP, enabled);\n    EnableWindow(CLEAR_LOG_BUTTON, enabled);')
    s = s.replace('JPatch2StyledDialogV212','JPatch2StyledDialogV213')
    s = replace_required(s, '    let client_w = s(520);\n    let client_h = s(245);\n', '    let long_dialog = message.chars().count() > 150 || message.contains("JPatch2.exe");\n    let client_w = s(if long_dialog { 640 } else { 540 });\n    let client_h = s(if long_dialog { 380 } else { 290 });\n', 'dialog sizing')
    s = s.replace('move_window(body, RectI { x: s(36), y: s(67), w: client_w - s(72), h: s(105) });','move_window(body, RectI { x: s(36), y: s(67), w: client_w - s(72), h: client_h - s(135) });')
    s = s.replace('outer_size_for_client(s(800), s(600))','outer_size_for_client(s(840), s(600))')
    s = s.replace('JPatch2MainWindowV212','JPatch2MainWindowV213')
    s = replace_required(s, '        let hwnd = CreateWindowExW(\n            0, class.as_ptr(), w(&title).as_ptr(), WS_OVERLAPPEDWINDOW,\n            CW_USEDEFAULT, CW_USEDEFAULT, width, height,\n            null_mut(), null_mut(), instance, null_mut(),\n        );\n', '        let (x, y) = centered_work_area_position(width, height);\n        let hwnd = CreateWindowExW(\n            0, class.as_ptr(), w(&title).as_ptr(), WS_OVERLAPPEDWINDOW,\n            x, y, width, height,\n            null_mut(), null_mut(), instance, null_mut(),\n        );\n', 'center main window')
    old_force = '''                ID_FORCE_HELP => {\n                    show_app_dialog(\n                        hwnd,\n                        "Принудительная установка",\n                        "--force разрешает продолжить, если LAST_UPDATE отсутствует или некорректен, а также установить патч не новее текущего.\\n\\nЕсли run.ini или LAST_UPDATE некорректен, JPatch2 не создаёт и не изменяет его после установки. Резервная копия и её проверка не отключаются.",\n                        3,\n                        false,\n                    );\n                }\n'''
    new_force = '''                ID_FORCE_HELP => {\n                    show_app_dialog(\n                        hwnd,\n                        "Принудительная установка",\n                        "--force разрешает продолжить установку, если LAST_UPDATE отсутствует или некорректен, а также если выбранный патч не новее установленного.\\n\\nЕсли run.ini или LAST_UPDATE отсутствует/некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\\n\\nРезервная копия и её обязательная проверка при --force не отключаются.",\n                        3,\n                        false,\n                    );\n                }\n                ID_CLI_HELP => {\n                    show_app_dialog(\n                        hwnd,\n                        "Тихая установка / CLI",\n                        "JPatch2 можно запускать без GUI из командной строки.\\n\\nОбычная установка:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --patch \\\"D:\\\\Updates\\\\JUPITER 2026-10-11 12-00.zip\\\"\\n\\nПринудительная установка:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --patch \\\"D:\\\\Updates\\\\JUPITER 2026-10-11 12-00.zip\\\" --force\\n\\nКоды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка обновления.",\n                        0,\n                        false,\n                    );\n                }\n'''
    s = replace_required(s, old_force, new_force, 'help handlers')
    s = s.replace('set_text(ACTION_STATUS, "Ошибка обновления — подробности в логе");','set_text(ACTION_STATUS, "Ошибка обновления.\\r\\nПодробности в логе.");')
    s = s.replace('let width = scale_for_dpi(800, dpi);','let width = scale_for_dpi(840, dpi);')
    p.write_text(s, encoding='utf-8')

p = ROOT / 'Cargo.toml'
s = p.read_text(encoding='utf-8').replace('version = "2.1.2"','version = "2.1.3"')
p.write_text(s, encoding='utf-8')

p = ROOT / 'build.rs'
s = p.read_text(encoding='utf-8').replace('2.1.2.0','2.1.3.0')
p.write_text(s, encoding='utf-8')

p = ROOT / 'README.md'
s = p.read_text(encoding='utf-8').replace('2.1.2','2.1.3')
marker = 'Интерфейс 2.1.3'
pos = s.find(marker)
if pos != -1 and 'окно открывается по центру' not in s.lower():
    end = s.find('\n\n', pos)
    if end != -1:
        addition = ('\n\nВ 2.1.3 главное окно открывается по центру рабочей области Windows. Статус под кнопкой установки поддерживает две строки без обрезания, справочные окна получили увеличенный размер, а в блоке установки поле `LAST_UPDATE` подписано как **«Установленный патч»**. Кнопка **CLI** открывает справку по установке без GUI.')
        s = s[:end] + addition + s[end:]
p.write_text(s, encoding='utf-8')

p = ROOT / 'CHANGELOG.md'
s = p.read_text(encoding='utf-8')
if '## 2.1.3 — 2026-10-12' not in s:
    section = '''## 2.1.3 — 2026-10-12\n\n### Интерфейс\n\n- Главное окно при запуске открывается по центру рабочей области Windows.\n- Статус под кнопкой «Установить обновление» переведён на две строки без обрезания длинных сообщений.\n- Увеличены справочные/ошибочные окна; длинный текст больше не должен обрезаться.\n- В информации об установке «Последнее» заменено на «Установленный патч».\n- Для отсутствующего `LAST_UPDATE` используется компактное значение «не определён», а необходимость `--force` показывается в панели действий.\n- Увеличен безопасный минимальный размер окна и перераспределена ширина полей информационного блока.\n- Добавлена компактная кнопка `CLI` со справкой по тихой установке из командной строки, примерами запуска и кодами выхода.\n\n'''
    s = s.replace('## 2.1.2 — 2026-10-11\n', section + '## 2.1.2 — 2026-10-11\n', 1)
p.write_text(s, encoding='utf-8')

print('JPatch2 2.1.3 patch applied')
