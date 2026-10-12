from pathlib import Path

p = Path('src/gui_v4.rs')
s = p.read_text(encoding='utf-8-sig')

def rep(old: str, new: str, count: int = 1):
    global s
    n = s.count(old)
    if n < count:
        raise SystemExit(f'Expected at least {count} occurrence(s), found {n}: {old[:120]!r}')
    s = s.replace(old, new, count)

rep('const ID_CLI_HELP: usize = 1009;\n', 'const ID_CLI_HELP: usize = 1009;\nconst ID_BACKUP_ONLY: usize = 1010;\nconst ID_DELETE_BACKUPS: usize = 1011;\n')
rep('const ID_BATCH_CLI_HELP: usize = 1110;\n', 'const ID_BATCH_CLI_HELP: usize = 1110;\nconst ID_BATCH_BACKUP_ONLY: usize = 1111;\nconst ID_BATCH_DELETE_BACKUPS: usize = 1112;\n')

rep('static mut CLI_HELP: HWND = null_mut();\n', 'static mut CLI_HELP: HWND = null_mut();\nstatic mut BACKUP_ONLY_CHECK: HWND = null_mut();\nstatic mut DELETE_BACKUPS_CHECK: HWND = null_mut();\n')
rep('static mut BATCH_CLI_HELP: HWND = null_mut();\n', 'static mut BATCH_CLI_HELP: HWND = null_mut();\nstatic mut BATCH_BACKUP_ONLY_CHECK: HWND = null_mut();\nstatic mut BATCH_DELETE_BACKUPS_CHECK: HWND = null_mut();\n')

rep('let top_h = sc(188);', 'let top_h = sc(220);')

rep('''unsafe fn force_checked() -> bool {
    SendMessageW(FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn batch_force_checked() -> bool {
    SendMessageW(BATCH_FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''', '''unsafe fn force_checked() -> bool {
    SendMessageW(FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn backup_only_checked() -> bool {
    SendMessageW(BACKUP_ONLY_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn delete_backups_checked() -> bool {
    SendMessageW(DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn batch_force_checked() -> bool {
    SendMessageW(BATCH_FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn batch_backup_only_checked() -> bool {
    SendMessageW(BATCH_BACKUP_ONLY_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn batch_delete_backups_checked() -> bool {
    SendMessageW(BATCH_DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''')

old = '''unsafe fn refresh_action_state() {
    if UPDATING && ACTIVE_TAB == 0 {
        ACTION_STATE_KIND = 2;
        INSTALL_RESULT_KIND = 1;
        set_text(ACTION_STATUS, "Обновление выполняется…");
        EnableWindow(INSTALL_BUTTON, 0);
        redraw(INSTALL_BUTTON);
        return;
    }
    if TARGET_VALID && PATCH_VALID {
        if !TARGET_LAST_UPDATE_VALID && !force_checked() {
            ACTION_STATE_KIND = 3;
            set_text(ACTION_STATUS, "Установленный патч не определён.\\r\\nВключите принудительную установку.");
        } else {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, "Готово к установке");
        }
        EnableWindow(INSTALL_BUTTON, 1);
    } else {
        ACTION_STATE_KIND = 0;
        set_text(ACTION_STATUS, "Выберите установку Jupiter\\r\\nи ZIP-патч.");
        EnableWindow(INSTALL_BUTTON, 0);
    }
    redraw(ACTION_STATUS);
    redraw(INSTALL_BUTTON);
}
'''
new = '''unsafe fn refresh_action_state() {
    if UPDATING && ACTIVE_TAB == 0 {
        ACTION_STATE_KIND = 2;
        INSTALL_RESULT_KIND = 1;
        set_text(ACTION_STATUS, if backup_only_checked() { "Создание резервной копии…" } else { "Обновление выполняется…" });
        EnableWindow(INSTALL_BUTTON, 0);
        redraw(INSTALL_BUTTON);
        return;
    }
    let backup_only = backup_only_checked();
    EnableWindow(PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_HELP, if backup_only { 0 } else { 1 });
    set_text(INSTALL_BUTTON, if backup_only { "Создать резервную копию" } else { "Установить обновление" });

    if backup_only {
        if TARGET_VALID {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, if delete_backups_checked() {
                "Готово к backup. После проверки нового\\r\\nпредыдущие backup будут удалены."
            } else {
                "Готово к созданию резервной копии"
            });
            EnableWindow(INSTALL_BUTTON, 1);
        } else {
            ACTION_STATE_KIND = 0;
            set_text(ACTION_STATUS, "Выберите установку Jupiter\\r\\nдля резервного копирования.");
            EnableWindow(INSTALL_BUTTON, 0);
        }
    } else if TARGET_VALID && PATCH_VALID {
        if !TARGET_LAST_UPDATE_VALID && !force_checked() {
            ACTION_STATE_KIND = 3;
            set_text(ACTION_STATUS, "Установленный патч не определён.\\r\\nВключите принудительную установку.");
        } else {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, "Готово к установке");
        }
        EnableWindow(INSTALL_BUTTON, 1);
    } else {
        ACTION_STATE_KIND = 0;
        set_text(ACTION_STATUS, "Выберите установку Jupiter\\r\\nи ZIP-патч.");
        EnableWindow(INSTALL_BUTTON, 0);
    }
    redraw(ACTION_STATUS);
    redraw(INSTALL_BUTTON);
}
'''
rep(old, new)

rep('if status == "Готов" && item.needs_force && !force {', 'if status == "Готов" && item.needs_force && !force && !batch_backup_only_checked() {')

old = '''unsafe fn refresh_batch_action_state() {
    if UPDATING && ACTIVE_TAB == 1 {
        BATCH_ACTION_STATE_KIND = 2;
        BATCH_RESULT_KIND = 1;
        set_text(BATCH_ACTION_STATUS, "Массовое обновление выполняется…");
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
        redraw(BATCH_INSTALL_BUTTON);
        return;
    }
    let total = batch_items().len();
    let selected = selected_batch_count();
    if total == 0 {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(BATCH_ACTION_STATUS, "Установки Jupiter не найдены.\\r\\nОбновите список.");
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if selected == 0 {
        BATCH_ACTION_STATE_KIND = 3;
        set_text(BATCH_ACTION_STATUS, &format!("Найдено: {}. Не выбрано ни одной установки.", total));
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if !BATCH_PATCH_VALID {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(BATCH_ACTION_STATUS, &format!("Выбрано установок: {} из {}.\\r\\nВыберите ZIP-патч.", selected, total));
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else {
        let needs_force = batch_items().iter().any(|item| item.selected && item.needs_force);
        if needs_force && !batch_force_checked() {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(BATCH_ACTION_STATUS, &format!("Выбрано: {} из {}. Для части установок\\r\\nнужна принудительная установка.", selected, total));
        } else {
            BATCH_ACTION_STATE_KIND = 1;
            set_text(BATCH_ACTION_STATUS, &format!("Готово. Выбрано установок: {} из {}.", selected, total));
        }
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    }
    redraw(BATCH_ACTION_STATUS);
    redraw(BATCH_INSTALL_BUTTON);
}
'''
new = '''unsafe fn refresh_batch_action_state() {
    if UPDATING && ACTIVE_TAB == 1 {
        BATCH_ACTION_STATE_KIND = 2;
        BATCH_RESULT_KIND = 1;
        set_text(BATCH_ACTION_STATUS, if batch_backup_only_checked() { "Массовое резервное копирование выполняется…" } else { "Массовое обновление выполняется…" });
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
        redraw(BATCH_INSTALL_BUTTON);
        return;
    }
    let backup_only = batch_backup_only_checked();
    EnableWindow(BATCH_PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_HELP, if backup_only { 0 } else { 1 });
    set_text(BATCH_INSTALL_BUTTON, if backup_only { "Создать backup выбранных" } else { "Обновить выбранные" });

    let total = batch_items().len();
    let selected = selected_batch_count();
    if total == 0 {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(BATCH_ACTION_STATUS, "Установки Jupiter не найдены.\\r\\nОбновите список.");
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if selected == 0 {
        BATCH_ACTION_STATE_KIND = 3;
        set_text(BATCH_ACTION_STATUS, &format!("Найдено: {}. Не выбрано ни одной установки.", total));
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if backup_only {
        BATCH_ACTION_STATE_KIND = 1;
        set_text(BATCH_ACTION_STATUS, if batch_delete_backups_checked() {
            &format!("Готово к backup: {} из {}. Предыдущие\\r\\nbackup будут удалены после проверки новых.", selected, total)
        } else {
            &format!("Готово к backup. Выбрано установок: {} из {}.", selected, total)
        });
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    } else if !BATCH_PATCH_VALID {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(BATCH_ACTION_STATUS, &format!("Выбрано установок: {} из {}.\\r\\nВыберите ZIP-патч.", selected, total));
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else {
        let needs_force = batch_items().iter().any(|item| item.selected && item.needs_force);
        if needs_force && !batch_force_checked() {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(BATCH_ACTION_STATUS, &format!("Выбрано: {} из {}. Для части установок\\r\\nнужна принудительная установка.", selected, total));
        } else {
            BATCH_ACTION_STATE_KIND = 1;
            set_text(BATCH_ACTION_STATUS, &format!("Готово. Выбрано установок: {} из {}.", selected, total));
        }
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    }
    redraw(BATCH_ACTION_STATUS);
    redraw(BATCH_INSTALL_BUTTON);
}
'''
rep(old, new)

old = '''unsafe fn set_single_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [TARGET_EDIT, TARGET_BROWSE, PATCH_EDIT, PATCH_BROWSE, FORCE_CHECK, FORCE_HELP, CLI_HELP, CLEAR_LOG_BUTTON, TAB_SINGLE_BUTTON, TAB_BATCH_BUTTON] {
        EnableWindow(control, enabled);
    }
    set_text(INSTALL_BUTTON, if working { "Установка…" } else { "Установить обновление" });
    refresh_action_state();
}
unsafe fn set_batch_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [BATCH_PATCH_EDIT, BATCH_PATCH_BROWSE, BATCH_REFRESH_BUTTON, BATCH_SELECT_ALL_BUTTON, BATCH_CLEAR_ALL_BUTTON, BATCH_LIST, BATCH_FORCE_CHECK, BATCH_FORCE_HELP, BATCH_CLI_HELP, CLEAR_LOG_BUTTON, TAB_SINGLE_BUTTON, TAB_BATCH_BUTTON] {
        EnableWindow(control, enabled);
    }
    set_text(BATCH_INSTALL_BUTTON, if working { "Обновление…" } else { "Обновить выбранные" });
    refresh_batch_action_state();
}
'''
new = '''unsafe fn set_single_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [TARGET_EDIT, TARGET_BROWSE, PATCH_EDIT, PATCH_BROWSE, FORCE_CHECK, FORCE_HELP, CLI_HELP, BACKUP_ONLY_CHECK, DELETE_BACKUPS_CHECK, CLEAR_LOG_BUTTON, TAB_SINGLE_BUTTON, TAB_BATCH_BUTTON] {
        EnableWindow(control, enabled);
    }
    set_text(INSTALL_BUTTON, if working {
        if backup_only_checked() { "Создание backup…" } else { "Установка…" }
    } else if backup_only_checked() { "Создать резервную копию" } else { "Установить обновление" });
    refresh_action_state();
}
unsafe fn set_batch_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [BATCH_PATCH_EDIT, BATCH_PATCH_BROWSE, BATCH_REFRESH_BUTTON, BATCH_SELECT_ALL_BUTTON, BATCH_CLEAR_ALL_BUTTON, BATCH_LIST, BATCH_FORCE_CHECK, BATCH_FORCE_HELP, BATCH_CLI_HELP, BATCH_BACKUP_ONLY_CHECK, BATCH_DELETE_BACKUPS_CHECK, CLEAR_LOG_BUTTON, TAB_SINGLE_BUTTON, TAB_BATCH_BUTTON] {
        EnableWindow(control, enabled);
    }
    set_text(BATCH_INSTALL_BUTTON, if working {
        if batch_backup_only_checked() { "Создание backup…" } else { "Обновление…" }
    } else if batch_backup_only_checked() { "Создать backup выбранных" } else { "Обновить выбранные" });
    refresh_batch_action_state();
}
'''
rep(old, new)

old = '''    move_window(INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(20), w: action.w - s(36), h: s(48) });
    let help_w = s(26);
    let cli_w = s(42);
    let help_x = action.right() - s(18) - help_w;
    let cli_x = help_x - s(8) - cli_w;
    let force_x = action.x + s(18);
    move_window(FORCE_CHECK, RectI { x: force_x, y: action.y + s(82), w: (cli_x - s(8) - force_x).max(s(170)), h: s(27) });
    move_window(FORCE_HELP, RectI { x: cli_x, y: action.y + s(80), w: help_w, h: s(27) });
    move_window(CLI_HELP, RectI { x: help_x - s(16), y: action.y + s(80), w: cli_w, h: s(27) });
    move_window(ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(120), w: action.w - s(36), h: s(54) });
'''
new = '''    move_window(INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(16), w: action.w - s(36), h: s(48) });
    let help_w = s(26);
    let cli_w = s(42);
    let help_x = action.right() - s(18) - help_w;
    let cli_x = help_x - s(8) - cli_w;
    let force_x = action.x + s(18);
    move_window(BACKUP_ONLY_CHECK, RectI { x: force_x, y: action.y + s(73), w: action.w - s(36), h: s(24) });
    move_window(DELETE_BACKUPS_CHECK, RectI { x: force_x, y: action.y + s(99), w: action.w - s(36), h: s(24) });
    move_window(FORCE_CHECK, RectI { x: force_x, y: action.y + s(126), w: (cli_x - s(8) - force_x).max(s(170)), h: s(27) });
    move_window(FORCE_HELP, RectI { x: cli_x, y: action.y + s(124), w: help_w, h: s(27) });
    move_window(CLI_HELP, RectI { x: help_x - s(16), y: action.y + s(124), w: cli_w, h: s(27) });
    move_window(ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(160), w: action.w - s(36), h: s(48) });
'''
rep(old, new)

old = '''    move_window(BATCH_INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(20), w: action.w - s(36), h: s(48) });
    move_window(BATCH_FORCE_CHECK, RectI { x: force_x, y: action.y + s(82), w: (cli_x - s(8) - force_x).max(s(170)), h: s(27) });
    move_window(BATCH_FORCE_HELP, RectI { x: cli_x, y: action.y + s(80), w: help_w, h: s(27) });
    move_window(BATCH_CLI_HELP, RectI { x: help_x - s(16), y: action.y + s(80), w: cli_w, h: s(27) });
    move_window(BATCH_ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(120), w: action.w - s(36), h: s(54) });
'''
new = '''    move_window(BATCH_INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(16), w: action.w - s(36), h: s(48) });
    move_window(BATCH_BACKUP_ONLY_CHECK, RectI { x: force_x, y: action.y + s(73), w: action.w - s(36), h: s(24) });
    move_window(BATCH_DELETE_BACKUPS_CHECK, RectI { x: force_x, y: action.y + s(99), w: action.w - s(36), h: s(24) });
    move_window(BATCH_FORCE_CHECK, RectI { x: force_x, y: action.y + s(126), w: (cli_x - s(8) - force_x).max(s(170)), h: s(27) });
    move_window(BATCH_FORCE_HELP, RectI { x: cli_x, y: action.y + s(124), w: help_w, h: s(27) });
    move_window(BATCH_CLI_HELP, RectI { x: help_x - s(16), y: action.y + s(124), w: cli_w, h: s(27) });
    move_window(BATCH_ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(160), w: action.w - s(36), h: s(48) });
'''
rep(old, new)

rep('unsafe fn single_controls() -> [HWND; 25] {', 'unsafe fn single_controls() -> [HWND; 27] {')
rep('''        FORCE_CHECK, FORCE_HELP, CLI_HELP, INSTALL_BUTTON, ACTION_STATUS, INFO_TITLE,
''', '''        FORCE_CHECK, FORCE_HELP, CLI_HELP, BACKUP_ONLY_CHECK, DELETE_BACKUPS_CHECK, INSTALL_BUTTON, ACTION_STATUS, INFO_TITLE,
''')
rep('unsafe fn batch_controls() -> [HWND; 13] {', 'unsafe fn batch_controls() -> [HWND; 15] {')
rep('''        BATCH_LIST_TITLE, BATCH_LIST, BATCH_FORCE_CHECK, BATCH_FORCE_HELP,
        BATCH_CLI_HELP, BATCH_INSTALL_BUTTON,
''', '''        BATCH_LIST_TITLE, BATCH_LIST, BATCH_FORCE_CHECK, BATCH_FORCE_HELP,
        BATCH_CLI_HELP, BATCH_BACKUP_ONLY_CHECK, BATCH_DELETE_BACKUPS_CHECK, BATCH_INSTALL_BUTTON,
''')

rep('''    FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_FORCE_HELP);
    CLI_HELP = make_control_ex(0, "BUTTON", "CLI", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_CLI_HELP);
    ACTION_STATUS = make_static(hwnd, "Выберите установку Jupiter\\r\\nи ZIP-патч.", SS_LEFT);
''', '''    FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_FORCE_HELP);
    CLI_HELP = make_control_ex(0, "BUTTON", "CLI", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_CLI_HELP);
    BACKUP_ONLY_CHECK = make_control_ex(0, "BUTTON", "Только бэкап", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, hwnd, ID_BACKUP_ONLY);
    DELETE_BACKUPS_CHECK = make_control_ex(0, "BUTTON", "Удалить предыдущие бэкапы", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, hwnd, ID_DELETE_BACKUPS);
    ACTION_STATUS = make_static(hwnd, "Выберите установку Jupiter\\r\\nи ZIP-патч.", SS_LEFT);
''')

rep('''    BATCH_FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_BATCH_FORCE_HELP);
    BATCH_CLI_HELP = make_control_ex(0, "BUTTON", "CLI", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_BATCH_CLI_HELP);
    BATCH_INSTALL_BUTTON = make_control_ex(0, "BUTTON", "Обновить выбранные", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, hwnd, ID_BATCH_INSTALL);
''', '''    BATCH_FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_BATCH_FORCE_HELP);
    BATCH_CLI_HELP = make_control_ex(0, "BUTTON", "CLI", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_BATCH_CLI_HELP);
    BATCH_BACKUP_ONLY_CHECK = make_control_ex(0, "BUTTON", "Только бэкап", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, hwnd, ID_BATCH_BACKUP_ONLY);
    BATCH_DELETE_BACKUPS_CHECK = make_control_ex(0, "BUTTON", "Удалить предыдущие бэкапы", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, hwnd, ID_BATCH_DELETE_BACKUPS);
    BATCH_INSTALL_BUTTON = make_control_ex(0, "BUTTON", "Обновить выбранные", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, hwnd, ID_BATCH_INSTALL);
''')

rep('''        "CLI / тихая и массовая установка",
        "Разовое обновление:\\nJPatch2.exe --target \\"C:\\\\JP\\" --patch \\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\"\\n\\nМассовое обновление всех найденных Jupiter:\\nJPatch2.exe --all --patch \\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\"\\n\\nПеред массовым обновлением CLI показывает найденные пути и запрашивает подтверждение. Параметр --y подтверждает запуск автоматически.\\n\\n--force включает принудительную установку.\\n--silent отключает финальное ожидание нажатия клавиши.\\n\\nКоды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка обновления (в массовом режиме — если хотя бы одна установка завершилась ошибкой).",
''', '''        "CLI / обновление и резервное копирование",
        "Разовое обновление:\\nJPatch2.exe --target \\"C:\\\\JP\\" --patch \\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\"\\n\\nТолько backup:\\nJPatch2.exe --target \\"C:\\\\JP\\" --backup-only\\n\\nМассовый backup всех найденных Jupiter:\\nJPatch2.exe --all --backup-only\\n\\n--delete-backups удаляет предыдущие backup JPatch2 только после успешной проверки нового.\\n--y автоматически подтверждает массовую операцию.\\n--force включает принудительную установку патча.\\n--silent отключает финальное ожидание нажатия клавиши.\\n\\nКоды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка операции (в массовом режиме — если хотя бы одна установка завершилась ошибкой).",
''')

rep('if control == FORCE_CHECK || control == BATCH_FORCE_CHECK {', 'if control == FORCE_CHECK || control == BATCH_FORCE_CHECK || control == BACKUP_ONLY_CHECK || control == DELETE_BACKUPS_CHECK || control == BATCH_BACKUP_ONLY_CHECK || control == BATCH_DELETE_BACKUPS_CHECK {')

rep('''                ID_FORCE => { reset_install_result(); refresh_action_state(); }
                ID_FORCE_HELP => show_force_help(hwnd),
''', '''                ID_FORCE => { reset_install_result(); refresh_action_state(); }
                ID_BACKUP_ONLY => {
                    reset_install_result();
                    if backup_only_checked() { SendMessageW(FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0); }
                    refresh_action_state();
                }
                ID_DELETE_BACKUPS => { reset_install_result(); refresh_action_state(); }
                ID_FORCE_HELP => show_force_help(hwnd),
''')

old = '''                ID_INSTALL => {
                    refresh_target();
                    refresh_patch();
                    if !TARGET_VALID || !PATCH_VALID {
                        show_app_dialog(hwnd, "Проверьте параметры", "Проверьте директорию Jupiter и архив обновления.", 3, false);
                        return 0;
                    }
                    let target = PathBuf::from(text(TARGET_EDIT).trim());
                    let patch = PathBuf::from(text(PATCH_EDIT).trim());
                    let force = force_checked();
                    clear_log();
                    set_single_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink = Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() { logger.warn(warn); }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info("Режим: GUI / разовое обновление");
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let options = InstallOptions { target, patch, force };
                        let result = updater::run_update(&options, &logger);
                        let (code, message) = match result {
                            Ok(()) => (0usize, "Обновление Jupiter завершено успешно".to_string()),
                            Err(error) => { logger.error(&error); (1usize, error) }
                        };
                        let boxed = Box::new(w(&message));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_DONE, code, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
                    });
                }
'''
new = '''                ID_INSTALL => {
                    refresh_target();
                    let backup_only = backup_only_checked();
                    if !backup_only { refresh_patch(); }
                    if !TARGET_VALID || (!backup_only && !PATCH_VALID) {
                        show_app_dialog(hwnd, "Проверьте параметры", if backup_only { "Проверьте директорию Jupiter." } else { "Проверьте директорию Jupiter и архив обновления." }, 3, false);
                        return 0;
                    }
                    let target = PathBuf::from(text(TARGET_EDIT).trim());
                    let patch = if backup_only { None } else { Some(PathBuf::from(text(PATCH_EDIT).trim())) };
                    let force = !backup_only && force_checked();
                    let delete_previous_backups = delete_backups_checked();
                    clear_log();
                    set_single_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink = Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() { logger.warn(warn); }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info(if backup_only { "Режим: GUI / разовый backup" } else { "Режим: GUI / разовое обновление" });
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let options = InstallOptions { target, patch, force, backup_only, delete_previous_backups };
                        let result = updater::run_update(&options, &logger);
                        let (code, message) = match result {
                            Ok(()) => (0usize, if backup_only { "Резервная копия Jupiter создана и проверена успешно".to_string() } else { "Обновление Jupiter завершено успешно".to_string() }),
                            Err(error) => { logger.error(&error); (1usize, error) }
                        };
                        let boxed = Box::new(w(&message));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_DONE, code, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
                    });
                }
'''
rep(old, new)

rep('''                ID_BATCH_FORCE => {
                    reset_batch_result();
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_FORCE_HELP => show_force_help(hwnd),
''', '''                ID_BATCH_FORCE => {
                    reset_batch_result();
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_BACKUP_ONLY => {
                    reset_batch_result();
                    if batch_backup_only_checked() { SendMessageW(BATCH_FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0); }
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_DELETE_BACKUPS => { reset_batch_result(); refresh_batch_action_state(); }
                ID_BATCH_FORCE_HELP => show_force_help(hwnd),
''')

old = '''                ID_BATCH_INSTALL => {
                    refresh_batch_patch();
                    sync_batch_selection_from_list();
                    if !BATCH_PATCH_VALID {
                        show_app_dialog(hwnd, "Проверьте параметры", "Выберите корректный ZIP-архив обновления.", 3, false);
                        return 0;
                    }
                    let selected: Vec<(usize, PathBuf)> = batch_items().iter().enumerate()
                        .filter(|(_, item)| item.selected)
                        .map(|(index, item)| (index, item.target.clone()))
                        .collect();
                    if selected.is_empty() {
                        show_app_dialog(hwnd, "Нет выбранных установок", "Выберите хотя бы одну установку Jupiter для обновления.", 3, false);
                        return 0;
                    }
                    let patch = PathBuf::from(text(BATCH_PATCH_EDIT).trim());
                    let force = batch_force_checked();
                    for (index, item) in batch_items().iter_mut().enumerate() {
                        if item.selected {
                            item.status = "В очереди".to_string();
                        } else {
                            item.status = "Пропущено".to_string();
                        }
                        if selected.iter().all(|(selected_index, _)| *selected_index != index) {
                            item.selected = false;
                        }
                    }
                    render_batch_list();
                    clear_log();
                    set_batch_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink = Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() { logger.warn(warn); }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info("Режим: GUI / массовое обновление");
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let total = selected.len();
                        let mut success = 0usize;
                        let mut errors = 0usize;
                        for (position, (row_index, target)) in selected.into_iter().enumerate() {
                            let n = position + 1;
                            post_batch_status(hwnd, row_index, 1, format!("Обновляется [{}/{}]", n, total));
                            logger.info(format!("========== [{}/{}] {} ==========" , n, total, target.display()));
                            let options = InstallOptions { target: target.clone(), patch: patch.clone(), force };
                            match updater::run_update(&options, &logger) {
                                Ok(()) => {
                                    success += 1;
                                    logger.success(format!("[{}/{}] {}: успешно", n, total, target.display()));
                                    post_batch_status(hwnd, row_index, 2, "Успешно".to_string());
                                }
                                Err(error) => {
                                    errors += 1;
                                    logger.error(format!("[{}/{}] {}: {}", n, total, target.display(), error));
                                    post_batch_status(hwnd, row_index, 3, format!("Ошибка: {}", error));
                                }
                            }
                        }
                        let summary = format!("Массовое обновление завершено. Успешно: {}, ошибок: {}", success, errors);
                        if errors == 0 { logger.success(&summary); } else { logger.warn(&summary); }
                        let boxed = Box::new(w(&summary));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_BATCH_DONE, errors as WPARAM, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
                    });
                }
'''
new = '''                ID_BATCH_INSTALL => {
                    let backup_only = batch_backup_only_checked();
                    if !backup_only { refresh_batch_patch(); }
                    sync_batch_selection_from_list();
                    if !backup_only && !BATCH_PATCH_VALID {
                        show_app_dialog(hwnd, "Проверьте параметры", "Выберите корректный ZIP-архив обновления.", 3, false);
                        return 0;
                    }
                    let selected: Vec<(usize, PathBuf)> = batch_items().iter().enumerate()
                        .filter(|(_, item)| item.selected)
                        .map(|(index, item)| (index, item.target.clone()))
                        .collect();
                    if selected.is_empty() {
                        show_app_dialog(hwnd, "Нет выбранных установок", if backup_only { "Выберите хотя бы одну установку Jupiter для резервного копирования." } else { "Выберите хотя бы одну установку Jupiter для обновления." }, 3, false);
                        return 0;
                    }
                    let patch = if backup_only { None } else { Some(PathBuf::from(text(BATCH_PATCH_EDIT).trim())) };
                    let force = !backup_only && batch_force_checked();
                    let delete_previous_backups = batch_delete_backups_checked();
                    for (index, item) in batch_items().iter_mut().enumerate() {
                        if item.selected {
                            item.status = "В очереди".to_string();
                        } else {
                            item.status = "Пропущено".to_string();
                        }
                        if selected.iter().all(|(selected_index, _)| *selected_index != index) {
                            item.selected = false;
                        }
                    }
                    render_batch_list();
                    clear_log();
                    set_batch_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink = Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() { logger.warn(warn); }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info(if backup_only { "Режим: GUI / массовый backup" } else { "Режим: GUI / массовое обновление" });
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let total = selected.len();
                        let mut success = 0usize;
                        let mut errors = 0usize;
                        for (position, (row_index, target)) in selected.into_iter().enumerate() {
                            let n = position + 1;
                            post_batch_status(hwnd, row_index, 1, format!(if backup_only { "Backup [{}/{}]" } else { "Обновляется [{}/{}]" }, n, total));
                            logger.info(format!("========== [{}/{}] {} ==========" , n, total, target.display()));
                            let options = InstallOptions { target: target.clone(), patch: patch.clone(), force, backup_only, delete_previous_backups };
                            match updater::run_update(&options, &logger) {
                                Ok(()) => {
                                    success += 1;
                                    logger.success(format!("[{}/{}] {}: успешно", n, total, target.display()));
                                    post_batch_status(hwnd, row_index, 2, if backup_only { "Backup создан".to_string() } else { "Успешно".to_string() });
                                }
                                Err(error) => {
                                    errors += 1;
                                    logger.error(format!("[{}/{}] {}: {}", n, total, target.display(), error));
                                    post_batch_status(hwnd, row_index, 3, format!("Ошибка: {}", error));
                                }
                            }
                        }
                        let operation = if backup_only { "Массовое резервное копирование" } else { "Массовое обновление" };
                        let summary = format!("{} завершено. Успешно: {}, ошибок: {}", operation, success, errors);
                        if errors == 0 { logger.success(&summary); } else { logger.warn(&summary); }
                        let boxed = Box::new(w(&summary));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_BATCH_DONE, errors as WPARAM, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
                    });
                }
'''
rep(old, new)

old = '''        WM_APP_DONE => {
            set_single_working_state(false);
            let boxed = Box::from_raw(lparam as *mut Vec<u16>);
            let n = boxed.iter().position(|&v| v == 0).unwrap_or(boxed.len());
            let message = String::from_utf16_lossy(&boxed[..n]);
            if wparam == 0 {
                refresh_target();
                INSTALL_RESULT_KIND = 2;
                ACTION_STATE_KIND = 1;
                set_text(ACTION_STATUS, "Обновление установлено успешно");
                redraw(INSTALL_BUTTON);
                show_app_dialog(hwnd, "Обновление завершено", &message, 1, false);
            } else {
                INSTALL_RESULT_KIND = 3;
                ACTION_STATE_KIND = 3;
                set_text(ACTION_STATUS, "Ошибка обновления.\\r\\nПодробности в логе.");
                redraw(INSTALL_BUTTON);
                show_app_dialog(hwnd, "Ошибка обновления", &message, 2, true);
            }
            0
        }
'''
new = '''        WM_APP_DONE => {
            set_single_working_state(false);
            let backup_only = backup_only_checked();
            let boxed = Box::from_raw(lparam as *mut Vec<u16>);
            let n = boxed.iter().position(|&v| v == 0).unwrap_or(boxed.len());
            let message = String::from_utf16_lossy(&boxed[..n]);
            if wparam == 0 {
                refresh_target();
                INSTALL_RESULT_KIND = 2;
                ACTION_STATE_KIND = 1;
                set_text(ACTION_STATUS, if backup_only { "Резервная копия создана успешно" } else { "Обновление установлено успешно" });
                redraw(INSTALL_BUTTON);
                show_app_dialog(hwnd, if backup_only { "Резервное копирование завершено" } else { "Обновление завершено" }, &message, 1, false);
            } else {
                INSTALL_RESULT_KIND = 3;
                ACTION_STATE_KIND = 3;
                set_text(ACTION_STATUS, "Ошибка операции.\\r\\nПодробности в логе.");
                redraw(INSTALL_BUTTON);
                show_app_dialog(hwnd, "Ошибка операции", &message, 2, true);
            }
            0
        }
'''
rep(old, new)

rep('''                show_app_dialog(hwnd, "Массовое обновление завершено", &message, 1, false);
''', '''                show_app_dialog(hwnd, if batch_backup_only_checked() { "Массовый backup завершён" } else { "Массовое обновление завершено" }, &message, 1, false);
''')
rep('''                show_app_dialog(hwnd, "Массовое обновление завершено с ошибками", &message, 2, true);
''', '''                show_app_dialog(hwnd, if batch_backup_only_checked() { "Массовый backup завершён с ошибками" } else { "Массовое обновление завершено с ошибками" }, &message, 2, true);
''')
rep('''                show_app_dialog(hwnd, "Обновление выполняется", "Закрытие JPatch2 до завершения операции недоступно.", 3, false);
''', '''                show_app_dialog(hwnd, "Операция выполняется", "Закрытие JPatch2 до завершения операции недоступно.", 3, false);
''')

s = s.replace('JPatch2StyledDialogV220', 'JPatch2StyledDialogV230')
s = s.replace('JPatch2MainWindowV220', 'JPatch2MainWindowV230')
rep('outer_size_for_client(s(900), s(660))', 'outer_size_for_client(s(900), s(700))')
rep('let client_h = scale_for_dpi(740, CURRENT_DPI);', 'let client_h = scale_for_dpi(780, CURRENT_DPI);')
rep('let height = scale_for_dpi(660, dpi);', 'let height = scale_for_dpi(700, dpi);')

p.write_text(s, encoding='utf-8')
print('gui_v4.rs patched for 2.3.0')
