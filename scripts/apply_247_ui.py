from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(text: str, old: str, new: str, label: str) -> str:
    count = text.count(old)
    if count != 1:
        raise RuntimeError(f"{label}: expected exactly 1 match, got {count}")
    return text.replace(old, new, 1)


# Version metadata only; updater behavior is intentionally untouched.
cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
cargo = replace_once(cargo, 'version = "2.4.6"', 'version = "2.4.7"', "Cargo version")
(ROOT / "Cargo.toml").write_text(cargo, encoding="utf-8")

build = (ROOT / "build.rs").read_text(encoding="utf-8")
build = build.replace("2.4.6.0", "2.4.7.0")
if "2.4.6.0" in build:
    raise RuntimeError("build.rs still contains 2.4.6.0")
(ROOT / "build.rs").write_text(build, encoding="utf-8")

readme_path = ROOT / "README.md"
readme = readme_path.read_text(encoding="utf-8")
readme = replace_once(readme, "Текущая версия: **2.4.6**.", "Текущая версия: **2.4.7**.", "README version")
readme_path.write_text(readme, encoding="utf-8")

main_path = ROOT / "src" / "main.rs"
main = main_path.read_text(encoding="utf-8")
main = replace_once(main, '#[path = "gui_v4.rs"]\nmod gui;', 'mod gui;', "main gui module")
main_path.write_text(main, encoding="utf-8")

# Promote the current GUI to the canonical src/gui.rs and remove historical copies.
gui_path = ROOT / "src" / "gui_v4.rs"
g = gui_path.read_text(encoding="utf-8")

# Dialog IDs/state for the unified styled dialogs.
g = replace_once(
    g,
    "const ID_DIALOG_OK: usize = 2001;\nconst ID_DIALOG_LOG: usize = 2002;",
    "const ID_DIALOG_OK: usize = 2001;\nconst ID_DIALOG_LOG: usize = 2002;\nconst ID_DIALOG_PRIMARY: usize = 2003;\nconst ID_DIALOG_SECONDARY: usize = 2004;",
    "dialog ids",
)
g = replace_once(
    g,
    "static mut DIALOG_KIND: i32 = 0;\nstatic mut DIALOG_CLASS_REGISTERED: bool = false;",
    "static mut DIALOG_KIND: i32 = 0;\nstatic mut DIALOG_RESULT: i32 = 0;\nstatic mut DIALOG_CLASS_REGISTERED: bool = false;",
    "dialog state",
)

# GUI-only translation of technical updater hints. Core/CLI/log messages stay unchanged.
g = replace_once(
    g,
    "fn set_text(hwnd: HWND, value: &str) {\n    unsafe {\n        SetWindowTextW(hwnd, w(value).as_ptr());\n        redraw(hwnd);\n    }\n}\n",
    "fn set_text(hwnd: HWND, value: &str) {\n    unsafe {\n        SetWindowTextW(hwnd, w(value).as_ptr());\n        redraw(hwnd);\n    }\n}\n\nfn gui_error_text(error: &str) -> String {\n    error\n        .replace(\n            \"Для принудительной установки используйте --force\",\n            \"Для продолжения включите «Принудительная установка»\",\n        )\n        .replace(\"--force\", \"«Принудительная установка»\")\n}\n",
    "gui error text",
)

# Move status messages to the wide left area so two-line messages are not clipped.
g = replace_once(
    g,
    "    move_window(\n        ACTION_STATUS,\n        RectI {\n            x: action.x + s(18),\n            y: action.y + s(174),\n            w: action.w - s(36),\n            h: s(34),\n        },\n    );",
    "    move_window(\n        ACTION_STATUS,\n        RectI {\n            x: left.x,\n            y: left.y + s(164),\n            w: left.w,\n            h: s(48),\n        },\n    );",
    "single status layout",
)
g = replace_once(
    g,
    "    move_window(\n        BATCH_ACTION_STATUS,\n        RectI {\n            x: action.x + s(18),\n            y: action.y + s(174),\n            w: action.w - s(36),\n            h: s(34),\n        },\n    );",
    "    move_window(\n        BATCH_ACTION_STATUS,\n        RectI {\n            x: left.x,\n            y: left.y + s(164),\n            w: left.w,\n            h: s(48),\n        },\n    );",
    "batch status layout",
)
g = replace_once(
    g,
    "    if control == ACTION_STATUS || control == BATCH_ACTION_STATUS {\n        (rgb(244, 248, 255), ACTION_BRUSH)",
    "    if control == ACTION_STATUS || control == BATCH_ACTION_STATUS {\n        (rgb(248, 250, 252), MAIN_BRUSH)",
    "status background",
)

# Batch list: owner-draw, readable disabled state, no horizontal scrollbar.
g = replace_once(
    g,
    "            | WS_VSCROLL\n            | WS_HSCROLL\n            | LBS_NOTIFY\n            | LBS_MULTIPLESEL\n            | LBS_NOINTEGRALHEIGHT,",
    "            | WS_VSCROLL\n            | LBS_NOTIFY\n            | LBS_MULTIPLESEL\n            | LBS_NOINTEGRALHEIGHT\n            | LBS_OWNERDRAWFIXED\n            | LBS_HASSTRINGS,",
    "batch list style",
)
g = replace_once(
    g,
    "        ID_BATCH_LIST,\n    );\n    BATCH_FORCE_CHECK = make_control_ex(",
    "        ID_BATCH_LIST,\n    );\n    SendMessageW(BATCH_LIST, LB_SETITEMHEIGHT, 0, s(27) as LPARAM);\n    BATCH_FORCE_CHECK = make_control_ex(",
    "batch item height",
)
g = replace_once(
    g,
    "    SendMessageW(BATCH_LIST, LB_SETHORIZONTALEXTENT, s(1500) as WPARAM, 0);\n",
    "",
    "remove horizontal extent",
)

# Terminology visible in the GUI.
replacements = {
    '"Создать backup выбранных"': '"Создать бэкап выбранных"',
    '"Создание backup…"': '"Создание бэкапа…"',
    '"Готово к backup: {} из {}. Предыдущие\\r\\nbackup будут удалены после проверки новых."': '"Готово к бэкапу: {} из {}. Предыдущие\\r\\nбэкапы будут удалены после проверки новых."',
    '"Готово к backup. Выбрано установок: {} из {}."': '"Готово к бэкапу. Выбрано установок: {} из {}."',
    '"Готово БЕЗ backup. Выбрано: {} из {}."': '"Готово БЕЗ резервной копии. Выбрано: {} из {}."',
    '"Backup [{}/{}]"': '"Бэкап [{}/{}]"',
    '"Backup создан"': '"Бэкап создан"',
    '"Обновление установлено без backup"': '"Обновление установлено без резервной копии"',
    '"Массовый backup завершён"': '"Массовое резервное копирование завершено"',
    '"Массовый backup завершён с ошибками"': '"Массовое резервное копирование завершено с ошибками"',
}
for old, new in replacements.items():
    g = g.replace(old, new)

# Unified styled dialogs. The title bar is always JPatch2; the semantic title is inside the dialog.
g = replace_once(
    g,
    "        w(title).as_ptr(),\n        style,",
    "        w(\"JPatch2\").as_ptr(),\n        style,",
    "styled dialog window title",
)
g = replace_once(
    g,
    "            let accent = match DIALOG_KIND {\n                1 => rgb(22, 163, 74),\n                2 => rgb(220, 38, 38),\n                _ => rgb(37, 99, 235),\n            };",
    "            let accent = match DIALOG_KIND {\n                1 => rgb(22, 163, 74),\n                2 => rgb(220, 38, 38),\n                3 => rgb(217, 119, 6),\n                _ => rgb(37, 99, 235),\n            };",
    "dialog accent",
)
g = replace_once(
    g,
    "                ID_DIALOG_OK => {\n                    DestroyWindow(hwnd);\n                }\n                ID_DIALOG_LOG => {",
    "                ID_DIALOG_OK => {\n                    DestroyWindow(hwnd);\n                }\n                ID_DIALOG_PRIMARY => {\n                    DIALOG_RESULT = 1;\n                    DestroyWindow(hwnd);\n                }\n                ID_DIALOG_SECONDARY => {\n                    DIALOG_RESULT = 2;\n                    DestroyWindow(hwnd);\n                }\n                ID_DIALOG_LOG => {",
    "dialog commands",
)
g = replace_once(
    g,
    "        WM_CLOSE => {\n            DestroyWindow(hwnd);\n            0\n        }",
    "        WM_CLOSE => {\n            if DIALOG_RESULT == 0 {\n                DIALOG_RESULT = 2;\n            }\n            DestroyWindow(hwnd);\n            0\n        }",
    "dialog close",
)

choice_dialog = r'''
unsafe fn show_choice_dialog(
    owner: HWND,
    title: &str,
    message: &str,
    kind: i32,
    primary_text: &str,
    secondary_text: &str,
    default_primary: bool,
) -> bool {
    DIALOG_KIND = kind;
    DIALOG_RESULT = 0;
    let instance = GetModuleHandleW(null());
    register_dialog_class(instance);
    let class = w("JPatch2StyledDialogV230");
    let style = WS_CAPTION | WS_SYSMENU | WS_POPUP;
    let ex = WS_EX_DLGMODALFRAME;
    let long_dialog = message.chars().count() > 220;
    let client_w = s(if long_dialog { 680 } else { 600 });
    let client_h = s(if long_dialog { 390 } else { 330 });
    let (win_w, win_h) = outer_size_for_client_with_style(client_w, client_h, style, ex);
    let mut owner_rect: RECT = zeroed();
    GetWindowRect(owner, &mut owner_rect);
    let x = owner_rect.left + ((owner_rect.right - owner_rect.left - win_w) / 2).max(0);
    let y = owner_rect.top + ((owner_rect.bottom - owner_rect.top - win_h) / 2).max(0);
    let dialog = CreateWindowExW(
        ex,
        class.as_ptr(),
        w("JPatch2").as_ptr(),
        style,
        x,
        y,
        win_w,
        win_h,
        owner,
        null_mut(),
        instance,
        null_mut(),
    );
    if dialog.is_null() {
        return false;
    }

    let heading = make_static(dialog, title, 0);
    apply_font(heading, HEADING_FONT);
    move_window(
        heading,
        RectI {
            x: s(36),
            y: s(24),
            w: client_w - s(72),
            h: s(28),
        },
    );
    let body = make_static(dialog, message, SS_LEFT);
    move_window(
        body,
        RectI {
            x: s(36),
            y: s(67),
            w: client_w - s(72),
            h: client_h - s(135),
        },
    );

    let secondary = make_control_ex(
        0,
        "BUTTON",
        secondary_text,
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | if default_primary { BS_PUSHBUTTON } else { BS_DEFPUSHBUTTON },
        dialog,
        ID_DIALOG_SECONDARY,
    );
    move_window(
        secondary,
        RectI {
            x: client_w - s(132),
            y: client_h - s(50),
            w: s(96),
            h: s(32),
        },
    );
    let primary = make_control_ex(
        0,
        "BUTTON",
        primary_text,
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | if default_primary { BS_DEFPUSHBUTTON } else { BS_PUSHBUTTON },
        dialog,
        ID_DIALOG_PRIMARY,
    );
    move_window(
        primary,
        RectI {
            x: client_w - s(240),
            y: client_h - s(50),
            w: s(100),
            h: s(32),
        },
    );

    EnableWindow(owner, 0);
    ShowWindow(dialog, SW_SHOW);
    UpdateWindow(dialog);
    SetForegroundWindow(dialog);
    SetFocus(if default_primary { primary } else { secondary });
    let mut msg: MSG = zeroed();
    while IsWindow(dialog) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&mut msg);
        DispatchMessageW(&mut msg);
    }
    EnableWindow(owner, 1);
    SetForegroundWindow(owner);
    RedrawWindow(
        owner,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
    DIALOG_RESULT == 1
}

unsafe fn show_text_dialog(owner: HWND, title: &str, message: &str) {
    DIALOG_KIND = 0;
    DIALOG_RESULT = 0;
    let instance = GetModuleHandleW(null());
    register_dialog_class(instance);
    let class = w("JPatch2StyledDialogV230");
    let style = WS_CAPTION | WS_SYSMENU | WS_POPUP | WS_THICKFRAME;
    let ex = WS_EX_DLGMODALFRAME;
    let client_w = s(760);
    let client_h = s(560);
    let (win_w, win_h) = outer_size_for_client_with_style(client_w, client_h, style, ex);
    let mut owner_rect: RECT = zeroed();
    GetWindowRect(owner, &mut owner_rect);
    let x = owner_rect.left + ((owner_rect.right - owner_rect.left - win_w) / 2).max(0);
    let y = owner_rect.top + ((owner_rect.bottom - owner_rect.top - win_h) / 2).max(0);
    let dialog = CreateWindowExW(
        ex,
        class.as_ptr(),
        w("JPatch2").as_ptr(),
        style,
        x,
        y,
        win_w,
        win_h,
        owner,
        null_mut(),
        instance,
        null_mut(),
    );
    if dialog.is_null() {
        return;
    }

    let heading = make_static(dialog, title, 0);
    apply_font(heading, HEADING_FONT);
    move_window(
        heading,
        RectI {
            x: s(36),
            y: s(24),
            w: client_w - s(72),
            h: s(28),
        },
    );

    let body_text = message.replace("\n", "\r\n");
    let body = make_control_ex(
        WS_EX_CLIENTEDGE,
        "EDIT",
        &body_text,
        WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY | WS_VSCROLL,
        dialog,
        0,
    );
    move_window(
        body,
        RectI {
            x: s(36),
            y: s(64),
            w: client_w - s(72),
            h: client_h - s(132),
        },
    );
    SendMessageW(body, EM_SETSEL as UINT, 0, 0);

    let close = make_control_ex(
        0,
        "BUTTON",
        "Закрыть",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
        dialog,
        ID_DIALOG_OK,
    );
    move_window(
        close,
        RectI {
            x: client_w - s(132),
            y: client_h - s(50),
            w: s(96),
            h: s(32),
        },
    );

    EnableWindow(owner, 0);
    ShowWindow(dialog, SW_SHOW);
    UpdateWindow(dialog);
    SetForegroundWindow(dialog);
    let mut msg: MSG = zeroed();
    while IsWindow(dialog) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&mut msg);
        DispatchMessageW(&mut msg);
    }
    EnableWindow(owner, 1);
    SetForegroundWindow(owner);
    RedrawWindow(
        owner,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
}

'''
g = replace_once(
    g,
    "unsafe fn confirm_no_backup(hwnd: HWND, installation_count: Option<usize>) -> bool {",
    choice_dialog + "unsafe fn confirm_no_backup(hwnd: HWND, installation_count: Option<usize>) -> bool {",
    "insert choice/text dialogs",
)

old_confirm = r'''    MessageBoxW(
        hwnd,
        w(&message).as_ptr(),
        w("JPatch2 — установка без backup").as_ptr(),
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) == IDYES
'''
new_confirm = r'''    show_choice_dialog(
        hwnd,
        "Установка без резервной копии",
        &message,
        3,
        "Да",
        "Нет",
        false,
    )
'''
g = replace_once(g, old_confirm, new_confirm, "no-backup dialog")

old_retry = r'''    let backup_note = if no_backup {
        "Установка выполняется без backup. При повторной попытке резервная копия создаваться не будет."
    } else if backup_verified {
        "Резервная копия уже создана и успешно проверена. При повторной попытке новый backup создаваться не будет."
    } else {
        "Резервная копия ещё не была успешно проверена. При повторной попытке этап создания backup будет выполнен заново."
    };
    let message = format!(
        "Установка завершилась ошибкой:\n\n{}\n\n{}\n\nПовторить попытку установки?",
        error, backup_note
    );
    MessageBoxW(
        hwnd,
        w(&message).as_ptr(),
        w("JPatch2 — ошибка установки").as_ptr(),
        MB_RETRYCANCEL | MB_ICONWARNING | MB_DEFBUTTON1,
    ) == IDRETRY
'''
new_retry = r'''    let backup_note = if no_backup {
        "Установка выполняется без резервной копии. При повторной попытке резервная копия создаваться не будет."
    } else if backup_verified {
        "Резервная копия уже создана и проверена. При повторной попытке новая копия создаваться не будет."
    } else {
        "Резервная копия ещё не создана. При повторной попытке JPatch2 создаст её заново."
    };
    let display_error = gui_error_text(error);
    let message = format!(
        "Установка завершилась ошибкой:\n\n{}\n\n{}\n\nПовторить попытку установки?",
        display_error, backup_note
    );
    show_choice_dialog(
        hwnd,
        "Ошибка установки",
        &message,
        2,
        "Повторить",
        "Отмена",
        true,
    )
'''
g = replace_once(g, old_retry, new_retry, "retry dialog")

old_force_help = r'''        "Принудительная установка разрешает продолжить, если установленный патч не определён: run.ini, секция [common] или LAST_UPDATE отсутствуют либо LAST_UPDATE невозможно разобрать. Также она разрешает установить патч, который не новее текущего.\n\nЕсли run.ini или LAST_UPDATE отсутствует или некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\n\nСам параметр --force не отключает резервную копию. Установку без backup можно включить отдельно явной опцией «Установить без бэкапа» / --no-backup.\n\nВ командной строке этому режиму соответствует параметр --force.",
'''
new_force_help = r'''        "Принудительная установка разрешает продолжить, если установленный патч не определён: run.ini, секция [common] или LAST_UPDATE отсутствуют либо LAST_UPDATE невозможно разобрать. Также она разрешает установить патч, который не новее текущего.\n\nЕсли run.ini или LAST_UPDATE отсутствует или некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\n\nПринудительная установка не отключает резервную копию. Установку без резервной копии можно включить отдельной опцией «Установить без бэкапа».\n\nДля командной строки этому режиму соответствует параметр --force.",
'''
g = replace_once(g, old_force_help, new_force_help, "force help")

g = replace_once(
    g,
    "    show_app_dialog(\n        hwnd,\n        \"CLI / обновление и резервное копирование\",",
    "    show_text_dialog(\n        hwnd,\n        \"CLI / обновление и резервное копирование\",",
    "CLI dialog function",
)
# show_text_dialog has no kind/show_log arguments.
g = replace_once(
    g,
    "Коды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка операции (в массовом режиме — если хотя бы одна установка завершилась ошибкой).\",\n        0,\n        false,\n    );\n}",
    "Коды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка операции (в массовом режиме — если хотя бы одна установка завершилась ошибкой).\",\n    );\n}",
    "CLI dialog tail",
)

# Owner-draw helpers for the batch list.
owner_draw = r'''
unsafe fn draw_batch_cell(
    hdc: winapi::shared::windef::HDC,
    value: &str,
    mut rect: RECT,
    text_color: COLORREF,
) {
    SetBkMode(hdc, TRANSPARENT as i32);
    SetTextColor(hdc, text_color);
    DrawTextW(
        hdc,
        w(value).as_ptr(),
        -1,
        &mut rect,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
}

unsafe fn draw_batch_list_item(item: &DRAWITEMSTRUCT) -> LRESULT {
    if item.itemID == u32::MAX {
        return 1;
    }
    let index = item.itemID as usize;
    let Some(entry) = batch_items().get(index) else {
        return 1;
    };
    let selected = (item.itemState & ODS_SELECTED) != 0;
    let disabled = IsWindowEnabled(BATCH_LIST) == 0;
    let (background, foreground) = if disabled && selected {
        (rgb(219, 234, 254), rgb(51, 65, 85))
    } else if disabled {
        (rgb(248, 250, 252), rgb(100, 116, 139))
    } else if selected {
        (rgb(37, 99, 235), rgb(255, 255, 255))
    } else {
        (rgb(255, 255, 255), rgb(15, 23, 42))
    };

    let brush = CreateSolidBrush(background);
    FillRect(item.hDC, &item.rcItem, brush);
    DeleteObject(brush as HGDIOBJ);

    let mut status = entry.status.clone();
    if status == "Готов"
        && entry.needs_force
        && !batch_force_checked()
        && !batch_backup_only_checked()
    {
        status = "Требуется принудительная установка".to_string();
    }

    let left = item.rcItem.left + s(8);
    let right = item.rcItem.right - s(8);
    let width = (right - left).max(s(120));
    let path_w = width * 38 / 100;
    let domino_w = width * 18 / 100;
    let patch_w = width * 25 / 100;
    let status_w = width - path_w - domino_w - patch_w;
    let top = item.rcItem.top;
    let bottom = item.rcItem.bottom;
    let mark = if selected { "☑" } else { "☐" };

    let path_rect = RECT {
        left,
        top,
        right: left + path_w - s(8),
        bottom,
    };
    let domino_rect = RECT {
        left: left + path_w,
        top,
        right: left + path_w + domino_w - s(8),
        bottom,
    };
    let patch_rect = RECT {
        left: left + path_w + domino_w,
        top,
        right: left + path_w + domino_w + patch_w - s(8),
        bottom,
    };
    let status_rect = RECT {
        left: left + path_w + domino_w + patch_w,
        top,
        right: left + path_w + domino_w + patch_w + status_w,
        bottom,
    };

    draw_batch_cell(
        item.hDC,
        &format!("{} {}", mark, entry.target.display()),
        path_rect,
        foreground,
    );
    draw_batch_cell(
        item.hDC,
        &format!("Domino8: {}", entry.domino_version),
        domino_rect,
        foreground,
    );
    draw_batch_cell(
        item.hDC,
        &format!("Патч: {}", entry.installed_patch),
        patch_rect,
        foreground,
    );
    draw_batch_cell(item.hDC, &status, status_rect, foreground);
    1
}

'''
g = replace_once(
    g,
    "unsafe fn post_batch_status(hwnd: HWND, index: usize, kind: i32, text: String) {",
    owner_draw + "unsafe fn post_batch_status(hwnd: HWND, index: usize, kind: i32, text: String) {",
    "batch owner draw helpers",
)
g = replace_once(
    g,
    "                ID_TAB_SINGLE | ID_TAB_BATCH => {",
    "                ID_BATCH_LIST => draw_batch_list_item(item),\n                ID_TAB_SINGLE | ID_TAB_BATCH => {",
    "batch owner draw dispatch",
)

# Sanitize technical --force wording in user-visible errors, not in logs.
g = replace_once(
    g,
    "                                        format!(\"Ошибка: {}\", error),",
    "                                        format!(\"Ошибка: {}\", gui_error_text(&error)),",
    "batch error display",
)
g = replace_once(
    g,
    "                show_app_dialog(hwnd, \"Ошибка операции\", &message, 2, true);",
    "                let display_message = gui_error_text(&message);\n                show_app_dialog(hwnd, \"Ошибка операции\", &display_message, 2, true);",
    "single final error display",
)

# Canonical GUI filename.
canonical = ROOT / "src" / "gui.rs"
canonical.write_text(g, encoding="utf-8")
for old_name in ["gui_v2.rs", "gui_v3.rs", "gui_v4.rs"]:
    old_path = ROOT / "src" / old_name
    if old_path.exists():
        old_path.unlink()

# Changelog entry.
changelog_path = ROOT / "CHANGELOG.md"
changelog = changelog_path.read_text(encoding="utf-8")
entry = """## 2.4.7 — 2026-10-15

### Косметические правки GUI

- Статус операции на обеих вкладках перенесён в широкую левую область, чтобы длинные и двухстрочные сообщения не обрезались.
- Предупреждения, вопросы и ошибки приведены к единому оформлению JPatch2; стандартные MessageBox для установки без резервной копии и повторной попытки больше не используются.
- В пользовательских сообщениях GUI технический `--force` заменён на понятную формулировку про «Принудительную установку»; CLI и технические логи не изменены.
- Окно справки CLI увеличено и получило прокручиваемое read-only поле, поэтому длинный текст больше не обрезается.
- Терминология backup/бэкап/резервная копия в обычном GUI приведена к более единообразному виду.
- Список установок в массовом режиме переведён на собственную отрисовку: текст остаётся читаемым во время обновления, длинные значения сокращаются многоточием, а статус остаётся видимым.
- Удалена горизонтальная прокрутка списка массового режима.
- Старые `gui_v2.rs`, `gui_v3.rs`, `gui_v4.rs` удалены; актуальный интерфейс хранится в `src/gui.rs`.
- Логика обновления, backup, retry, процессов и Restart Manager не изменялась.

"""
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
if entry.splitlines()[0] not in changelog:
    changelog = replace_once(changelog, marker, marker + entry, "changelog marker")
changelog_path.write_text(changelog, encoding="utf-8")

print("JPatch2 2.4.7 UI patch applied")
