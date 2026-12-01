// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use crate::logging::{LogSink, Logger};
use crate::updater::{self, InstallOptions, PatchInfo, TargetInfo};
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;
use winapi::ctypes::c_void;
use winapi::shared::minwindef::{DWORD, HINSTANCE, LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::{COLORREF, HBRUSH, HFONT, HGDIOBJ, HMENU, HWND, RECT};
use winapi::um::commdlg::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::wingdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, GetDeviceCaps, GetStockObject, LineTo,
    MoveToEx, RoundRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL,
    LOGPIXELSX, OPAQUE, OUT_DEFAULT_PRECIS, PS_SOLID, TRANSPARENT,
};
use winapi::um::winuser::*;

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: HWND,
    pidl_root: *const c_void,
    psz_display_name: *mut u16,
    lpsz_title: *const u16,
    ul_flags: UINT,
    lpfn: *mut c_void,
    l_param: LPARAM,
    i_image: i32,
}

const BIF_RETURNONLYFSDIRS_LOCAL: UINT = 0x0001;
const EM_SETCUEBANNER_LOCAL: UINT = 0x1501;

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(lpbi: *const BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
}

const ID_TAB_SINGLE: usize = 900;
const ID_TAB_BATCH: usize = 901;
const ID_TARGET: usize = 1001;
const ID_TARGET_BROWSE: usize = 1002;
const ID_PATCH: usize = 1003;
const ID_PATCH_BROWSE: usize = 1004;
const ID_FORCE: usize = 1005;
const ID_INSTALL: usize = 1006;
const ID_FORCE_HELP: usize = 1007;
const ID_CLEAR_LOG: usize = 1008;
const ID_CLI_HELP: usize = 1009;
const ID_BACKUP_ONLY: usize = 1010;
const ID_DELETE_BACKUPS: usize = 1011;
const ID_NO_BACKUP: usize = 1012;

const ID_BATCH_PATCH: usize = 1101;
const ID_BATCH_PATCH_BROWSE: usize = 1102;
const ID_BATCH_REFRESH: usize = 1103;
const ID_BATCH_SELECT_ALL: usize = 1104;
const ID_BATCH_CLEAR_ALL: usize = 1105;
const ID_BATCH_LIST: usize = 1106;
const ID_BATCH_FORCE: usize = 1107;
const ID_BATCH_INSTALL: usize = 1108;
const ID_BATCH_FORCE_HELP: usize = 1109;
const ID_BATCH_CLI_HELP: usize = 1110;
const ID_BATCH_BACKUP_ONLY: usize = 1111;
const ID_BATCH_DELETE_BACKUPS: usize = 1112;
const ID_BATCH_NO_BACKUP: usize = 1113;

const ID_DIALOG_OK: usize = 2001;
const ID_DIALOG_LOG: usize = 2002;
const ID_DIALOG_PRIMARY: usize = 2003;
const ID_DIALOG_SECONDARY: usize = 2004;

const WM_APP_LOG: UINT = WM_APP + 1;
const WM_APP_DONE: UINT = WM_APP + 2;
const WM_APP_BATCH_STATUS: UINT = WM_APP + 3;
const WM_APP_BATCH_DONE: UINT = WM_APP + 4;

static mut TAB_SINGLE_BUTTON: HWND = null_mut();
static mut TAB_BATCH_BUTTON: HWND = null_mut();

static mut TARGET_LABEL: HWND = null_mut();
static mut TARGET_EDIT: HWND = null_mut();
static mut TARGET_BROWSE: HWND = null_mut();
static mut PATCH_LABEL: HWND = null_mut();
static mut PATCH_EDIT: HWND = null_mut();
static mut PATCH_BROWSE: HWND = null_mut();
static mut FORCE_CHECK: HWND = null_mut();
static mut FORCE_HELP: HWND = null_mut();
static mut CLI_HELP: HWND = null_mut();
static mut BACKUP_ONLY_CHECK: HWND = null_mut();
static mut DELETE_BACKUPS_CHECK: HWND = null_mut();
static mut NO_BACKUP_CHECK: HWND = null_mut();
static mut INSTALL_BUTTON: HWND = null_mut();
static mut ACTION_STATUS: HWND = null_mut();
static mut INFO_TITLE: HWND = null_mut();
static mut TARGET_INFO_TITLE: HWND = null_mut();
static mut TARGET_STATE: HWND = null_mut();
static mut TARGET_VERSION_KEY: HWND = null_mut();
static mut TARGET_VERSION_VALUE: HWND = null_mut();
static mut TARGET_UPDATE_KEY: HWND = null_mut();
static mut TARGET_UPDATE_VALUE: HWND = null_mut();
static mut TARGET_STRUCTURE_KEY: HWND = null_mut();
static mut TARGET_STRUCTURE_VALUE: HWND = null_mut();
static mut PATCH_INFO_TITLE: HWND = null_mut();
static mut PATCH_STATE: HWND = null_mut();
static mut PATCH_NAME_KEY: HWND = null_mut();
static mut PATCH_NAME_VALUE: HWND = null_mut();
static mut PATCH_DATE_KEY: HWND = null_mut();
static mut PATCH_DATE_VALUE: HWND = null_mut();
static mut PATCH_SIZE_KEY: HWND = null_mut();
static mut PATCH_SIZE_VALUE: HWND = null_mut();

static mut BATCH_PATCH_LABEL: HWND = null_mut();
static mut BATCH_PATCH_EDIT: HWND = null_mut();
static mut BATCH_PATCH_BROWSE: HWND = null_mut();
static mut BATCH_PATCH_INFO: HWND = null_mut();
static mut BATCH_REFRESH_BUTTON: HWND = null_mut();
static mut BATCH_SELECT_ALL_BUTTON: HWND = null_mut();
static mut BATCH_CLEAR_ALL_BUTTON: HWND = null_mut();
static mut BATCH_LIST_TITLE: HWND = null_mut();
static mut BATCH_LIST: HWND = null_mut();
static mut BATCH_FORCE_CHECK: HWND = null_mut();
static mut BATCH_FORCE_HELP: HWND = null_mut();
static mut BATCH_CLI_HELP: HWND = null_mut();
static mut BATCH_BACKUP_ONLY_CHECK: HWND = null_mut();
static mut BATCH_DELETE_BACKUPS_CHECK: HWND = null_mut();
static mut BATCH_NO_BACKUP_CHECK: HWND = null_mut();
static mut BATCH_INSTALL_BUTTON: HWND = null_mut();
static mut BATCH_ACTION_STATUS: HWND = null_mut();

static mut LOG_TITLE: HWND = null_mut();
static mut CLEAR_LOG_BUTTON: HWND = null_mut();
static mut LOG_EDIT: HWND = null_mut();

static mut GUI_FONT: HFONT = null_mut();
static mut HEADING_FONT: HFONT = null_mut();
static mut LOG_FONT: HFONT = null_mut();
static mut MAIN_BRUSH: HBRUSH = null_mut();
static mut CARD_BRUSH: HBRUSH = null_mut();
static mut ACTION_BRUSH: HBRUSH = null_mut();

static mut CURRENT_DPI: u32 = 96;
static mut ACTIVE_TAB: i32 = 0;
static mut TARGET_VALID: bool = false;
static mut PATCH_VALID: bool = false;
static mut TARGET_LAST_UPDATE_VALID: bool = true;
static mut BATCH_PATCH_VALID: bool = false;
static mut UPDATING: bool = false;
static mut TARGET_STATE_KIND: i32 = 0;
static mut PATCH_STATE_KIND: i32 = 0;
static mut ACTION_STATE_KIND: i32 = 0;
static mut BATCH_ACTION_STATE_KIND: i32 = 0;
static mut INSTALL_RESULT_KIND: i32 = 0;
static mut BATCH_RESULT_KIND: i32 = 0;
static mut DIALOG_KIND: i32 = 0;
static mut DIALOG_RESULT: i32 = 0;
static mut DIALOG_CLASS_REGISTERED: bool = false;
static mut BATCH_ITEMS_PTR: *mut Vec<BatchItem> = null_mut();

#[derive(Clone, Debug)]
struct BatchItem {
    target: PathBuf,
    domino_version: String,
    installed_patch: String,
    needs_force: bool,
    status: String,
    selected: bool,
}

#[derive(Debug)]
struct BatchStatusPayload {
    index: usize,
    kind: i32,
    text: String,
}

#[derive(Copy, Clone, Debug)]
struct RectI {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl RectI {
    fn right(self) -> i32 {
        self.x + self.w
    }
    fn bottom(self) -> i32 {
        self.y + self.h
    }
}

#[derive(Copy, Clone, Debug)]
struct Layout {
    client_w: i32,
    client_h: i32,
    margin: i32,
    gap: i32,
    tab_y: i32,
    top_left: RectI,
    action_card: RectI,
    info_card: RectI,
    log_card: RectI,
}

fn w(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as COLORREF) | ((g as COLORREF) << 8) | ((b as COLORREF) << 16)
}
fn scale_for_dpi(value: i32, dpi: u32) -> i32 {
    ((value as i64 * dpi as i64 + 48) / 96) as i32
}
unsafe fn s(value: i32) -> i32 {
    scale_for_dpi(value, CURRENT_DPI)
}

fn layout_for_size(client_w: i32, client_h: i32, dpi: u32) -> Layout {
    let sc = |v| scale_for_dpi(v, dpi);
    let margin = sc(20);
    let gap = sc(16);
    let tab_y = sc(10);
    let content_y = sc(68);
    let action_w = sc(350);
    let top_h = sc(220);
    let info_h = sc(206);
    let action_x = client_w - margin - action_w;
    let left_w = (action_x - gap - margin).max(sc(460));
    let top_left = RectI {
        x: margin,
        y: content_y,
        w: left_w,
        h: top_h,
    };
    let action_card = RectI {
        x: action_x,
        y: content_y,
        w: action_w,
        h: top_h,
    };
    let info_y = content_y + top_h + gap;
    let info_card = RectI {
        x: margin,
        y: info_y,
        w: client_w - margin * 2,
        h: info_h,
    };
    let log_y = info_y + info_h + gap;
    let log_h = (client_h - log_y - margin).max(sc(150));
    let log_card = RectI {
        x: margin,
        y: log_y,
        w: client_w - margin * 2,
        h: log_h,
    };
    Layout {
        client_w,
        client_h,
        margin,
        gap,
        tab_y,
        top_left,
        action_card,
        info_card,
        log_card,
    }
}

unsafe fn current_layout(hwnd: HWND) -> Layout {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    layout_for_size(rc.right - rc.left, rc.bottom - rc.top, CURRENT_DPI)
}
unsafe fn system_dpi() -> u32 {
    let dc = GetDC(null_mut());
    if dc.is_null() {
        return 96;
    }
    let dpi = GetDeviceCaps(dc, LOGPIXELSX);
    ReleaseDC(null_mut(), dc);
    if dpi <= 0 {
        96
    } else {
        dpi as u32
    }
}
unsafe fn outer_size_for_client_with_style(
    client_w: i32,
    client_h: i32,
    style: DWORD,
    ex: DWORD,
) -> (i32, i32) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    AdjustWindowRectEx(&mut rc, style, 0, ex);
    (rc.right - rc.left, rc.bottom - rc.top)
}
unsafe fn outer_size_for_client(client_w: i32, client_h: i32) -> (i32, i32) {
    outer_size_for_client_with_style(client_w, client_h, WS_OVERLAPPEDWINDOW, 0)
}
unsafe fn centered_work_area_position(width: i32, height: i32) -> (i32, i32) {
    let mut work: RECT = zeroed();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0) != 0 {
        let work_w = work.right - work.left;
        let work_h = work.bottom - work.top;
        (
            work.left + ((work_w - width) / 2).max(0),
            work.top + ((work_h - height) / 2).max(0),
        )
    } else {
        let screen_w = GetSystemMetrics(SM_CXSCREEN);
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        (
            ((screen_w - width) / 2).max(0),
            ((screen_h - height) / 2).max(0),
        )
    }
}

fn text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        let mut buffer = vec![0u16; n as usize + 1];
        GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..n as usize])
    }
}
unsafe fn redraw(hwnd: HWND) {
    if !hwnd.is_null() {
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW,
        );
    }
}
fn set_text(hwnd: HWND, value: &str) {
    unsafe {
        SetWindowTextW(hwnd, w(value).as_ptr());
        redraw(hwnd);
    }
}

fn gui_error_text(error: &str) -> String {
    error
        .replace(
            "Для принудительной установки используйте --force",
            "Для продолжения включите «Принудительная установка»",
        )
        .replace("--force", "«Принудительная установка»")
}
unsafe fn set_cue_banner(hwnd: HWND, value: &str) {
    let value = w(value);
    SendMessageW(hwnd, EM_SETCUEBANNER_LOCAL, 1, value.as_ptr() as LPARAM);
}

unsafe fn make_font(face: &str, logical_height: i32, weight: i32) -> HFONT {
    let font = CreateFontW(
        -s(logical_height),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as DWORD,
        OUT_DEFAULT_PRECIS as DWORD,
        CLIP_DEFAULT_PRECIS as DWORD,
        CLEARTYPE_QUALITY as DWORD,
        (DEFAULT_PITCH | FF_DONTCARE) as DWORD,
        w(face).as_ptr(),
    );
    if font.is_null() {
        GetStockObject(DEFAULT_GUI_FONT as i32) as HFONT
    } else {
        font
    }
}
unsafe fn apply_font(hwnd: HWND, font: HFONT) {
    SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1);
}
unsafe fn make_control_ex(
    ex_style: DWORD,
    class: &str,
    value: &str,
    style: DWORD,
    parent: HWND,
    id: usize,
) -> HWND {
    let hwnd = CreateWindowExW(
        ex_style,
        w(class).as_ptr(),
        w(value).as_ptr(),
        style,
        0,
        0,
        1,
        1,
        parent,
        id as HMENU,
        GetModuleHandleW(null()),
        null_mut(),
    );
    apply_font(hwnd, GUI_FONT);
    hwnd
}
unsafe fn make_static(parent: HWND, value: &str, style: DWORD) -> HWND {
    make_control_ex(
        0,
        "STATIC",
        value,
        WS_CHILD | WS_VISIBLE | SS_NOPREFIX | style,
        parent,
        0,
    )
}
unsafe fn move_window(hwnd: HWND, rect: RectI) {
    MoveWindow(hwnd, rect.x, rect.y, rect.w.max(1), rect.h.max(1), 1);
}
unsafe fn show_controls(handles: &[HWND], visible: bool) {
    let cmd = if visible { SW_SHOW } else { SW_HIDE };
    for &h in handles {
        ShowWindow(h, cmd);
    }
}
unsafe fn batch_items() -> &'static mut Vec<BatchItem> {
    &mut *BATCH_ITEMS_PTR
}

fn browse_zip(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let mut buffer = vec![0u16; 32768];
        let filter = w("ZIP архивы (*.zip)\0*.zip\0Все файлы (*.*)\0*.*\0\0");
        let mut ofn: OPENFILENAMEW = zeroed();
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buffer.as_mut_ptr();
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
        if GetOpenFileNameW(&mut ofn) != 0 {
            let n = buffer.iter().position(|&v| v == 0).unwrap_or(0);
            Some(PathBuf::from(String::from_utf16_lossy(&buffer[..n])))
        } else {
            None
        }
    }
}
fn browse_folder(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let title = w("Выберите каталог установки, внутри которого находится папка JUPITER");
        let mut bi: BrowseInfoW = zeroed();
        bi.hwnd_owner = owner;
        bi.lpsz_title = title.as_ptr();
        bi.ul_flags = BIF_RETURNONLYFSDIRS_LOCAL;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path = vec![0u16; 32768];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
        winapi::um::combaseapi::CoTaskMemFree(pidl);
        if ok == 0 {
            return None;
        }
        let n = path.iter().position(|&v| v == 0).unwrap_or(0);
        Some(PathBuf::from(String::from_utf16_lossy(&path[..n])))
    }
}
fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} ГБ", bytes as f64 / 1024.0 / 1024.0 / 1024.0)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} МБ", bytes as f64 / 1024.0 / 1024.0)
    } else if bytes >= 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{} байт", bytes)
    }
}

unsafe fn set_target_info_empty() {
    TARGET_VALID = false;
    TARGET_LAST_UPDATE_VALID = true;
    TARGET_STATE_KIND = 0;
    set_text(TARGET_STATE, "Выберите каталог установки Jupiter");
    set_text(TARGET_VERSION_VALUE, "—");
    set_text(TARGET_UPDATE_VALUE, "—");
    set_text(TARGET_STRUCTURE_VALUE, "BIN / PROJECT / config");
}
unsafe fn set_target_info(info: &TargetInfo) {
    TARGET_VALID = true;
    TARGET_STATE_KIND = 1;
    set_text(
        TARGET_STATE,
        &format!("✓ Найдена: {}", info.target.display()),
    );
    set_text(TARGET_VERSION_VALUE, &info.domino_version);
    set_text(TARGET_STRUCTURE_VALUE, "BIN / PROJECT / config   ✓");
    match info.last_update {
        Some(value) => {
            TARGET_LAST_UPDATE_VALID = true;
            set_text(
                TARGET_UPDATE_VALUE,
                &value.format("%d.%m.%Y %H:%M:%S").to_string(),
            );
        }
        None => {
            TARGET_LAST_UPDATE_VALID = false;
            set_text(TARGET_UPDATE_VALUE, "не определён");
        }
    }
}
unsafe fn set_patch_info_empty() {
    PATCH_VALID = false;
    PATCH_STATE_KIND = 0;
    set_text(PATCH_STATE, "Выберите ZIP-архив обновления");
    set_text(PATCH_NAME_VALUE, "—");
    set_text(PATCH_DATE_VALUE, "—");
    set_text(PATCH_SIZE_VALUE, "—");
}
unsafe fn set_patch_info(info: &PatchInfo) {
    PATCH_VALID = true;
    PATCH_STATE_KIND = 1;
    set_text(PATCH_STATE, "✓ Файл выбран");
    set_text(PATCH_NAME_VALUE, &info.file_name);
    set_text(
        PATCH_DATE_VALUE,
        &info.patch_datetime.format("%d.%m.%Y %H:%M:%S").to_string(),
    );
    set_text(
        PATCH_SIZE_VALUE,
        &format!("{} ({} байт)", format_bytes(info.size), info.size),
    );
}
unsafe fn force_checked() -> bool {
    SendMessageW(FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn backup_only_checked() -> bool {
    SendMessageW(BACKUP_ONLY_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn delete_backups_checked() -> bool {
    SendMessageW(DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn no_backup_checked() -> bool {
    SendMessageW(NO_BACKUP_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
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
unsafe fn batch_no_backup_checked() -> bool {
    SendMessageW(BATCH_NO_BACKUP_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn reset_install_result() {
    if !UPDATING {
        INSTALL_RESULT_KIND = 0;
        redraw(INSTALL_BUTTON);
    }
}
unsafe fn reset_batch_result() {
    if !UPDATING {
        BATCH_RESULT_KIND = 0;
        redraw(BATCH_INSTALL_BUTTON);
    }
}
unsafe fn refresh_action_state() {
    if UPDATING && ACTIVE_TAB == 0 {
        ACTION_STATE_KIND = 2;
        INSTALL_RESULT_KIND = 1;
        set_text(
            ACTION_STATUS,
            if backup_only_checked() {
                "Создание резервной копии…"
            } else {
                "Обновление выполняется…"
            },
        );
        EnableWindow(INSTALL_BUTTON, 0);
        redraw(INSTALL_BUTTON);
        return;
    }
    let backup_only = backup_only_checked();
    let no_backup = no_backup_checked();
    EnableWindow(PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_HELP, if backup_only { 0 } else { 1 });
    EnableWindow(DELETE_BACKUPS_CHECK, if no_backup { 0 } else { 1 });
    set_text(
        INSTALL_BUTTON,
        if backup_only {
            "Создать резервную копию"
        } else {
            "Установить обновление"
        },
    );

    if backup_only {
        if TARGET_VALID {
            ACTION_STATE_KIND = 1;
            set_text(
                ACTION_STATUS,
                if delete_backups_checked() {
                    "Готово к backup. После проверки нового\r\nпредыдущие backup будут удалены."
                } else {
                    "Готово к созданию резервной копии"
                },
            );
            EnableWindow(INSTALL_BUTTON, 1);
        } else {
            ACTION_STATE_KIND = 0;
            set_text(
                ACTION_STATUS,
                "Выберите установку Jupiter\r\nдля резервного копирования.",
            );
            EnableWindow(INSTALL_BUTTON, 0);
        }
    } else if TARGET_VALID && PATCH_VALID {
        if !TARGET_LAST_UPDATE_VALID && !force_checked() {
            ACTION_STATE_KIND = 3;
            set_text(
                ACTION_STATUS,
                "Установленный патч не определён.\r\nВключите принудительную установку.",
            );
        } else if no_backup {
            ACTION_STATE_KIND = 3;
            set_text(ACTION_STATUS, "Готово к установке БЕЗ резервной копии");
        } else {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, "Готово к установке");
        }
        EnableWindow(INSTALL_BUTTON, 1);
    } else {
        ACTION_STATE_KIND = 0;
        set_text(ACTION_STATUS, "Выберите установку Jupiter\r\nи ZIP-патч.");
        EnableWindow(INSTALL_BUTTON, 0);
    }
    redraw(ACTION_STATUS);
    redraw(INSTALL_BUTTON);
}

unsafe fn refresh_target() {
    let raw = text(TARGET_EDIT);
    if raw.trim().is_empty() {
        set_target_info_empty();
    } else {
        match updater::inspect_target_info(&PathBuf::from(raw.trim())) {
            Ok(info) => set_target_info(&info),
            Err(error) => {
                TARGET_VALID = false;
                TARGET_LAST_UPDATE_VALID = true;
                TARGET_STATE_KIND = 2;
                set_text(TARGET_STATE, &format!("Не найден Jupiter: {}", error));
                set_text(TARGET_VERSION_VALUE, "—");
                set_text(TARGET_UPDATE_VALUE, "—");
                set_text(TARGET_STRUCTURE_VALUE, "BIN / PROJECT / config");
            }
        }
    }
    refresh_action_state();
}
unsafe fn refresh_patch() {
    let raw = text(PATCH_EDIT);
    if raw.trim().is_empty() {
        set_patch_info_empty();
    } else {
        match updater::inspect_patch_info(&PathBuf::from(raw.trim())) {
            Ok(info) => set_patch_info(&info),
            Err(error) => {
                PATCH_VALID = false;
                PATCH_STATE_KIND = 2;
                set_text(PATCH_STATE, &format!("Ошибка архива: {}", error));
                set_text(PATCH_NAME_VALUE, "—");
                set_text(PATCH_DATE_VALUE, "—");
                set_text(PATCH_SIZE_VALUE, "—");
            }
        }
    }
    refresh_action_state();
}
unsafe fn auto_detect_target() {
    let candidates = updater::find_jupiter_installations();
    match candidates.len() {
        1 => {
            let jupiter = &candidates[0];
            let selected = jupiter.parent().unwrap_or(jupiter.as_path());
            SetWindowTextW(TARGET_EDIT, w(&selected.to_string_lossy()).as_ptr());
            refresh_target();
            if TARGET_VALID {
                TARGET_STATE_KIND = 1;
                set_text(
                    TARGET_STATE,
                    &format!("✓ Найдена автоматически: {}", jupiter.display()),
                );
            }
        }
        n if n > 1 => {
            ACTION_STATE_KIND = 3;
            set_text(
                ACTION_STATUS,
                &format!(
                    "Найдено установок Jupiter: {}.\r\nВыберите нужную вручную.",
                    n
                ),
            );
            EnableWindow(INSTALL_BUTTON, 0);
        }
        _ => {}
    }
}

unsafe fn refresh_batch_patch() {
    let raw = text(BATCH_PATCH_EDIT);
    if raw.trim().is_empty() {
        BATCH_PATCH_VALID = false;
        set_text(BATCH_PATCH_INFO, "Выберите ZIP-архив обновления Jupiter");
    } else {
        match updater::inspect_patch_info(&PathBuf::from(raw.trim())) {
            Ok(info) => {
                BATCH_PATCH_VALID = true;
                set_text(
                    BATCH_PATCH_INFO,
                    &format!(
                        "✓ {}   •   {}   •   {}",
                        info.file_name,
                        info.patch_datetime.format("%d.%m.%Y %H:%M"),
                        format_bytes(info.size)
                    ),
                );
            }
            Err(error) => {
                BATCH_PATCH_VALID = false;
                set_text(BATCH_PATCH_INFO, &format!("Ошибка архива: {}", error));
            }
        }
    }
    refresh_batch_action_state();
}

unsafe fn render_batch_list() {
    SendMessageW(BATCH_LIST, WM_SETREDRAW, 0, 0);
    SendMessageW(BATCH_LIST, LB_RESETCONTENT, 0, 0);
    let force = batch_force_checked();
    for (index, item) in batch_items().iter().enumerate() {
        let mark = if item.selected { "☑" } else { "☐" };
        let mut status = item.status.clone();
        if status == "Готов" && item.needs_force && !force && !batch_backup_only_checked() {
            status = "Требуется принудительная установка".to_string();
        }
        let row = format!(
            "{} {}   |   Domino8: {}   |   Установленный патч: {}   |   {}",
            mark,
            item.target.display(),
            item.domino_version,
            item.installed_patch,
            status,
        );
        let wide = w(&row);
        SendMessageW(BATCH_LIST, LB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
        if item.selected {
            SendMessageW(BATCH_LIST, LB_SETSEL, 1, index as LPARAM);
        }
    }
    SendMessageW(BATCH_LIST, WM_SETREDRAW, 1, 0);
    redraw(BATCH_LIST);
}

unsafe fn sync_batch_selection_from_list() {
    for (index, item) in batch_items().iter_mut().enumerate() {
        let selected = SendMessageW(BATCH_LIST, LB_GETSEL, index as WPARAM, 0);
        if selected != LB_ERR as isize {
            item.selected = selected > 0;
        }
    }
}

unsafe fn selected_batch_count() -> usize {
    batch_items().iter().filter(|item| item.selected).count()
}

unsafe fn refresh_batch_action_state() {
    if UPDATING && ACTIVE_TAB == 1 {
        BATCH_ACTION_STATE_KIND = 2;
        BATCH_RESULT_KIND = 1;
        set_text(
            BATCH_ACTION_STATUS,
            if batch_backup_only_checked() {
                "Массовое резервное копирование выполняется…"
            } else {
                "Массовое обновление выполняется…"
            },
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
        redraw(BATCH_INSTALL_BUTTON);
        return;
    }
    let backup_only = batch_backup_only_checked();
    let no_backup = batch_no_backup_checked();
    EnableWindow(BATCH_PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_HELP, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_DELETE_BACKUPS_CHECK, if no_backup { 0 } else { 1 });
    set_text(
        BATCH_INSTALL_BUTTON,
        if backup_only {
            "Создать бэкап выбранных"
        } else {
            "Обновить выбранные"
        },
    );

    let total = batch_items().len();
    let selected = selected_batch_count();
    if total == 0 {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(
            BATCH_ACTION_STATUS,
            "Установки Jupiter не найдены.\r\nОбновите список.",
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if selected == 0 {
        BATCH_ACTION_STATE_KIND = 3;
        set_text(
            BATCH_ACTION_STATUS,
            &format!("Найдено: {}. Не выбрано ни одной установки.", total),
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if backup_only {
        BATCH_ACTION_STATE_KIND = 1;
        let backup_status = if batch_delete_backups_checked() {
            format!("Готово к бэкапу: {} из {}. Предыдущие\r\nбэкапы будут удалены после проверки новых.", selected, total)
        } else {
            format!(
                "Готово к бэкапу. Выбрано установок: {} из {}.",
                selected, total
            )
        };
        set_text(BATCH_ACTION_STATUS, &backup_status);
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    } else if !BATCH_PATCH_VALID {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(
            BATCH_ACTION_STATUS,
            &format!(
                "Выбрано установок: {} из {}.\r\nВыберите ZIP-патч.",
                selected, total
            ),
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else {
        let needs_force = batch_items()
            .iter()
            .any(|item| item.selected && item.needs_force);
        if needs_force && !batch_force_checked() {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(
                BATCH_ACTION_STATUS,
                &format!(
                    "Выбрано: {} из {}. Для части установок\r\nнужна принудительная установка.",
                    selected, total
                ),
            );
        } else if no_backup {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(
                BATCH_ACTION_STATUS,
                &format!(
                    "Готово БЕЗ резервной копии. Выбрано: {} из {}.",
                    selected, total
                ),
            );
        } else {
            BATCH_ACTION_STATE_KIND = 1;
            set_text(
                BATCH_ACTION_STATUS,
                &format!("Готово. Выбрано установок: {} из {}.", selected, total),
            );
        }
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    }
    redraw(BATCH_ACTION_STATUS);
    redraw(BATCH_INSTALL_BUTTON);
}

unsafe fn refresh_batch_installations() {
    let found = updater::find_jupiter_installations();
    let items = batch_items();
    items.clear();
    for target in found {
        match updater::inspect_target_info(&target) {
            Ok(info) => {
                let installed_patch = info
                    .last_update
                    .map(|v| v.format("%d.%m.%Y %H:%M:%S").to_string())
                    .unwrap_or_else(|| "не определён".to_string());
                items.push(BatchItem {
                    target: info.target,
                    domino_version: info.domino_version,
                    installed_patch,
                    needs_force: info.last_update.is_none(),
                    status: "Готов".to_string(),
                    selected: true,
                });
            }
            Err(error) => items.push(BatchItem {
                target,
                domino_version: "—".to_string(),
                installed_patch: "—".to_string(),
                needs_force: false,
                status: format!("Ошибка проверки: {}", error),
                selected: false,
            }),
        }
    }
    render_batch_list();
    set_text(
        BATCH_LIST_TITLE,
        &format!("Установки Jupiter — найдено {}", items.len()),
    );
    refresh_batch_action_state();
}

unsafe fn set_batch_selection(value: bool) {
    for item in batch_items().iter_mut() {
        item.selected = value;
    }
    render_batch_list();
    refresh_batch_action_state();
}

fn post_log(hwnd: HWND, line: String) {
    let mut value = line;
    value.push_str("\r\n");
    let boxed = Box::new(w(&value));
    let ptr = Box::into_raw(boxed);
    unsafe {
        if PostMessageW(hwnd, WM_APP_LOG, 0, ptr as LPARAM) == 0 {
            drop(Box::from_raw(ptr));
        }
    }
}
unsafe fn append_log(line: &[u16]) {
    SendMessageW(LOG_EDIT, WM_SETREDRAW, 0, 0);
    let end = GetWindowTextLengthW(LOG_EDIT);
    SendMessageW(LOG_EDIT, EM_SETSEL as UINT, end as WPARAM, end as LPARAM);
    SendMessageW(LOG_EDIT, EM_REPLACESEL as UINT, 0, line.as_ptr() as LPARAM);
    let new_end = GetWindowTextLengthW(LOG_EDIT);
    SendMessageW(
        LOG_EDIT,
        EM_SETSEL as UINT,
        new_end as WPARAM,
        new_end as LPARAM,
    );
    SendMessageW(LOG_EDIT, EM_SCROLLCARET as UINT, 0, 0);
    SendMessageW(LOG_EDIT, WM_VSCROLL, SB_BOTTOM as WPARAM, 0);
    SendMessageW(LOG_EDIT, WM_SETREDRAW, 1, 0);
    redraw(LOG_EDIT);
}
unsafe fn clear_log() {
    SetWindowTextW(LOG_EDIT, w("").as_ptr());
    redraw(LOG_EDIT);
}

unsafe fn set_single_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [
        TARGET_EDIT,
        TARGET_BROWSE,
        PATCH_EDIT,
        PATCH_BROWSE,
        FORCE_CHECK,
        FORCE_HELP,
        CLI_HELP,
        BACKUP_ONLY_CHECK,
        DELETE_BACKUPS_CHECK,
        NO_BACKUP_CHECK,
        CLEAR_LOG_BUTTON,
        TAB_SINGLE_BUTTON,
        TAB_BATCH_BUTTON,
    ] {
        EnableWindow(control, enabled);
    }
    set_text(
        INSTALL_BUTTON,
        if working {
            if backup_only_checked() {
                "Создание бэкапа…"
            } else {
                "Установка…"
            }
        } else if backup_only_checked() {
            "Создать резервную копию"
        } else {
            "Установить обновление"
        },
    );
    refresh_action_state();
}
unsafe fn set_batch_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    for control in [
        BATCH_PATCH_EDIT,
        BATCH_PATCH_BROWSE,
        BATCH_REFRESH_BUTTON,
        BATCH_SELECT_ALL_BUTTON,
        BATCH_CLEAR_ALL_BUTTON,
        BATCH_LIST,
        BATCH_FORCE_CHECK,
        BATCH_FORCE_HELP,
        BATCH_CLI_HELP,
        BATCH_BACKUP_ONLY_CHECK,
        BATCH_DELETE_BACKUPS_CHECK,
        BATCH_NO_BACKUP_CHECK,
        CLEAR_LOG_BUTTON,
        TAB_SINGLE_BUTTON,
        TAB_BATCH_BUTTON,
    ] {
        EnableWindow(control, enabled);
    }
    set_text(
        BATCH_INSTALL_BUTTON,
        if working {
            if batch_backup_only_checked() {
                "Создание бэкапа…"
            } else {
                "Обновление…"
            }
        } else if batch_backup_only_checked() {
            "Создать бэкап выбранных"
        } else {
            "Обновить выбранные"
        },
    );
    refresh_batch_action_state();
}

unsafe fn draw_card(
    hdc: winapi::shared::windef::HDC,
    rect: RectI,
    fill: COLORREF,
    border: COLORREF,
    radius: i32,
) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID as i32, 1, border);
    let old_brush = SelectObject(hdc, brush as HGDIOBJ);
    let old_pen = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(
        hdc,
        rect.x,
        rect.y,
        rect.right(),
        rect.bottom(),
        radius,
        radius,
    );
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    DeleteObject(brush as HGDIOBJ);
    DeleteObject(pen as HGDIOBJ);
}
unsafe fn draw_divider(hdc: winapi::shared::windef::HDC, x: i32, y1: i32, y2: i32) {
    let pen = CreatePen(PS_SOLID as i32, 1, rgb(226, 232, 240));
    let old = SelectObject(hdc, pen as HGDIOBJ);
    MoveToEx(hdc, x, y1, null_mut());
    LineTo(hdc, x, y2);
    SelectObject(hdc, old);
    DeleteObject(pen as HGDIOBJ);
}

unsafe fn layout_controls(hwnd: HWND) {
    let layout = current_layout(hwnd);
    let left = layout.top_left;
    let action = layout.action_card;
    let info = layout.info_card;
    let log = layout.log_card;
    let browse_w = s(96);
    let gap = s(10);
    let edit_h = s(32);

    move_window(
        TAB_SINGLE_BUTTON,
        RectI {
            x: layout.margin,
            y: layout.tab_y,
            w: s(192),
            h: s(44),
        },
    );
    move_window(
        TAB_BATCH_BUTTON,
        RectI {
            x: layout.margin + s(204),
            y: layout.tab_y,
            w: s(224),
            h: s(44),
        },
    );

    move_window(
        TARGET_LABEL,
        RectI {
            x: left.x,
            y: left.y + s(4),
            w: left.w,
            h: s(24),
        },
    );
    move_window(
        TARGET_EDIT,
        RectI {
            x: left.x,
            y: left.y + s(34),
            w: left.w - browse_w - gap,
            h: edit_h,
        },
    );
    move_window(
        TARGET_BROWSE,
        RectI {
            x: left.right() - browse_w,
            y: left.y + s(33),
            w: browse_w,
            h: s(34),
        },
    );
    move_window(
        PATCH_LABEL,
        RectI {
            x: left.x,
            y: left.y + s(91),
            w: left.w,
            h: s(24),
        },
    );
    move_window(
        PATCH_EDIT,
        RectI {
            x: left.x,
            y: left.y + s(121),
            w: left.w - browse_w - gap,
            h: edit_h,
        },
    );
    move_window(
        PATCH_BROWSE,
        RectI {
            x: left.right() - browse_w,
            y: left.y + s(120),
            w: browse_w,
            h: s(34),
        },
    );

    move_window(
        INSTALL_BUTTON,
        RectI {
            x: action.x + s(18),
            y: action.y + s(16),
            w: action.w - s(36),
            h: s(48),
        },
    );
    let help_w = s(26);
    let cli_w = s(42);
    let help_x = action.right() - s(18) - help_w;
    let cli_x = help_x - s(8) - cli_w;
    let force_x = action.x + s(18);
    move_window(
        BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(72),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        NO_BACKUP_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(96),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(120),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(145),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(25),
        },
    );
    move_window(
        FORCE_HELP,
        RectI {
            x: cli_x,
            y: action.y + s(143),
            w: help_w,
            h: s(27),
        },
    );
    move_window(
        CLI_HELP,
        RectI {
            x: help_x - s(16),
            y: action.y + s(143),
            w: cli_w,
            h: s(27),
        },
    );
    move_window(
        ACTION_STATUS,
        RectI {
            x: left.x,
            y: left.y + s(164),
            w: left.w,
            h: s(48),
        },
    );

    move_window(
        BATCH_PATCH_LABEL,
        RectI {
            x: left.x,
            y: left.y + s(4),
            w: left.w,
            h: s(24),
        },
    );
    move_window(
        BATCH_PATCH_EDIT,
        RectI {
            x: left.x,
            y: left.y + s(34),
            w: left.w - browse_w - gap,
            h: edit_h,
        },
    );
    move_window(
        BATCH_PATCH_BROWSE,
        RectI {
            x: left.right() - browse_w,
            y: left.y + s(33),
            w: browse_w,
            h: s(34),
        },
    );
    move_window(
        BATCH_PATCH_INFO,
        RectI {
            x: left.x,
            y: left.y + s(76),
            w: left.w,
            h: s(28),
        },
    );
    move_window(
        BATCH_REFRESH_BUTTON,
        RectI {
            x: left.x,
            y: left.y + s(122),
            w: s(140),
            h: s(34),
        },
    );
    move_window(
        BATCH_SELECT_ALL_BUTTON,
        RectI {
            x: left.x + s(150),
            y: left.y + s(122),
            w: s(120),
            h: s(34),
        },
    );
    move_window(
        BATCH_CLEAR_ALL_BUTTON,
        RectI {
            x: left.x + s(280),
            y: left.y + s(122),
            w: s(120),
            h: s(34),
        },
    );

    move_window(
        BATCH_INSTALL_BUTTON,
        RectI {
            x: action.x + s(18),
            y: action.y + s(16),
            w: action.w - s(36),
            h: s(48),
        },
    );
    move_window(
        BATCH_BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(72),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_NO_BACKUP_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(96),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(120),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(145),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(25),
        },
    );
    move_window(
        BATCH_FORCE_HELP,
        RectI {
            x: cli_x,
            y: action.y + s(143),
            w: help_w,
            h: s(27),
        },
    );
    move_window(
        BATCH_CLI_HELP,
        RectI {
            x: help_x - s(16),
            y: action.y + s(143),
            w: cli_w,
            h: s(27),
        },
    );
    move_window(
        BATCH_ACTION_STATUS,
        RectI {
            x: left.x,
            y: left.y + s(164),
            w: left.w,
            h: s(48),
        },
    );

    move_window(
        INFO_TITLE,
        RectI {
            x: info.x + s(20),
            y: info.y + s(13),
            w: s(180),
            h: s(25),
        },
    );
    let divider_x = info.x + info.w / 2;
    let left_x = info.x + s(48);
    let left_w = divider_x - left_x - s(24);
    let right_x = divider_x + s(28);
    let right_w = info.right() - right_x - s(24);
    let info_top = info.y + s(45);
    let left_key_w = s(164);
    let right_key_w = s(150);
    let line_h = s(25);

    move_window(
        TARGET_INFO_TITLE,
        RectI {
            x: left_x,
            y: info_top,
            w: left_w,
            h: s(24),
        },
    );
    move_window(
        TARGET_STATE,
        RectI {
            x: left_x,
            y: info_top + s(27),
            w: left_w,
            h: s(24),
        },
    );
    move_window(
        TARGET_VERSION_KEY,
        RectI {
            x: left_x,
            y: info_top + s(58),
            w: left_key_w,
            h: line_h,
        },
    );
    move_window(
        TARGET_VERSION_VALUE,
        RectI {
            x: left_x + left_key_w,
            y: info_top + s(58),
            w: left_w - left_key_w,
            h: line_h,
        },
    );
    move_window(
        TARGET_UPDATE_KEY,
        RectI {
            x: left_x,
            y: info_top + s(83),
            w: left_key_w,
            h: line_h,
        },
    );
    move_window(
        TARGET_UPDATE_VALUE,
        RectI {
            x: left_x + left_key_w,
            y: info_top + s(83),
            w: left_w - left_key_w,
            h: line_h,
        },
    );
    move_window(
        TARGET_STRUCTURE_KEY,
        RectI {
            x: left_x,
            y: info_top + s(108),
            w: left_key_w,
            h: line_h,
        },
    );
    move_window(
        TARGET_STRUCTURE_VALUE,
        RectI {
            x: left_x + left_key_w,
            y: info_top + s(108),
            w: left_w - left_key_w,
            h: line_h,
        },
    );

    move_window(
        PATCH_INFO_TITLE,
        RectI {
            x: right_x,
            y: info_top,
            w: right_w,
            h: s(24),
        },
    );
    move_window(
        PATCH_STATE,
        RectI {
            x: right_x,
            y: info_top + s(27),
            w: right_w,
            h: s(24),
        },
    );
    move_window(
        PATCH_NAME_KEY,
        RectI {
            x: right_x,
            y: info_top + s(58),
            w: right_key_w,
            h: line_h,
        },
    );
    move_window(
        PATCH_NAME_VALUE,
        RectI {
            x: right_x + right_key_w,
            y: info_top + s(58),
            w: right_w - right_key_w,
            h: line_h,
        },
    );
    move_window(
        PATCH_DATE_KEY,
        RectI {
            x: right_x,
            y: info_top + s(83),
            w: right_key_w,
            h: line_h,
        },
    );
    move_window(
        PATCH_DATE_VALUE,
        RectI {
            x: right_x + right_key_w,
            y: info_top + s(83),
            w: right_w - right_key_w,
            h: line_h,
        },
    );
    move_window(
        PATCH_SIZE_KEY,
        RectI {
            x: right_x,
            y: info_top + s(108),
            w: right_key_w,
            h: line_h,
        },
    );
    move_window(
        PATCH_SIZE_VALUE,
        RectI {
            x: right_x + right_key_w,
            y: info_top + s(108),
            w: right_w - right_key_w,
            h: line_h,
        },
    );

    move_window(
        BATCH_LIST_TITLE,
        RectI {
            x: info.x + s(20),
            y: info.y + s(13),
            w: info.w - s(40),
            h: s(25),
        },
    );
    move_window(
        BATCH_LIST,
        RectI {
            x: info.x + s(20),
            y: info.y + s(48),
            w: info.w - s(40),
            h: info.h - s(68),
        },
    );

    move_window(
        LOG_TITLE,
        RectI {
            x: log.x + s(22),
            y: log.y + s(14),
            w: s(190),
            h: s(26),
        },
    );
    move_window(
        CLEAR_LOG_BUTTON,
        RectI {
            x: log.right() - s(144),
            y: log.y + s(10),
            w: s(122),
            h: s(31),
        },
    );
    move_window(
        LOG_EDIT,
        RectI {
            x: log.x + s(20),
            y: log.y + s(50),
            w: log.w - s(40),
            h: (log.h - s(70)).max(s(110)),
        },
    );

    RedrawWindow(
        hwnd,
        null(),
        null_mut(),
        RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
    );
}

unsafe fn single_controls() -> [HWND; 28] {
    [
        TARGET_LABEL,
        TARGET_EDIT,
        TARGET_BROWSE,
        PATCH_LABEL,
        PATCH_EDIT,
        PATCH_BROWSE,
        FORCE_CHECK,
        FORCE_HELP,
        CLI_HELP,
        BACKUP_ONLY_CHECK,
        DELETE_BACKUPS_CHECK,
        NO_BACKUP_CHECK,
        INSTALL_BUTTON,
        ACTION_STATUS,
        INFO_TITLE,
        TARGET_INFO_TITLE,
        TARGET_STATE,
        TARGET_VERSION_KEY,
        TARGET_VERSION_VALUE,
        TARGET_UPDATE_KEY,
        TARGET_UPDATE_VALUE,
        TARGET_STRUCTURE_KEY,
        TARGET_STRUCTURE_VALUE,
        PATCH_INFO_TITLE,
        PATCH_STATE,
        PATCH_NAME_KEY,
        PATCH_NAME_VALUE,
        PATCH_DATE_KEY,
    ]
}
unsafe fn single_extra_controls() -> [HWND; 3] {
    [PATCH_DATE_VALUE, PATCH_SIZE_KEY, PATCH_SIZE_VALUE]
}
unsafe fn batch_controls() -> [HWND; 16] {
    [
        BATCH_PATCH_LABEL,
        BATCH_PATCH_EDIT,
        BATCH_PATCH_BROWSE,
        BATCH_PATCH_INFO,
        BATCH_REFRESH_BUTTON,
        BATCH_SELECT_ALL_BUTTON,
        BATCH_CLEAR_ALL_BUTTON,
        BATCH_LIST_TITLE,
        BATCH_LIST,
        BATCH_FORCE_CHECK,
        BATCH_FORCE_HELP,
        BATCH_CLI_HELP,
        BATCH_BACKUP_ONLY_CHECK,
        BATCH_DELETE_BACKUPS_CHECK,
        BATCH_NO_BACKUP_CHECK,
        BATCH_INSTALL_BUTTON,
    ]
}
unsafe fn set_active_tab(hwnd: HWND, tab: i32) {
    if UPDATING {
        return;
    }
    ACTIVE_TAB = tab;
    show_controls(&single_controls(), tab == 0);
    show_controls(&single_extra_controls(), tab == 0);
    ShowWindow(ACTION_STATUS, if tab == 0 { SW_SHOW } else { SW_HIDE });
    show_controls(&batch_controls(), tab == 1);
    ShowWindow(
        BATCH_ACTION_STATUS,
        if tab == 1 { SW_SHOW } else { SW_HIDE },
    );
    if tab == 1 {
        if text(BATCH_PATCH_EDIT).trim().is_empty() {
            let single_patch = text(PATCH_EDIT);
            if !single_patch.trim().is_empty() {
                SetWindowTextW(BATCH_PATCH_EDIT, w(&single_patch).as_ptr());
                refresh_batch_patch();
            }
        }
        if batch_items().is_empty() {
            refresh_batch_installations();
        }
    }
    redraw(TAB_SINGLE_BUTTON);
    redraw(TAB_BATCH_BUTTON);
    layout_controls(hwnd);
}

unsafe fn create_controls(hwnd: HWND) {
    if BATCH_ITEMS_PTR.is_null() {
        BATCH_ITEMS_PTR = Box::into_raw(Box::new(Vec::new()));
    }

    TAB_SINGLE_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Разовое обновление",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        hwnd,
        ID_TAB_SINGLE,
    );
    TAB_BATCH_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Массовое обновление",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        hwnd,
        ID_TAB_BATCH,
    );

    TARGET_LABEL = make_static(hwnd, "Директория Jupiter", 0);
    TARGET_EDIT = make_control_ex(
        WS_EX_CLIENTEDGE,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        hwnd,
        ID_TARGET,
    );
    set_cue_banner(TARGET_EDIT, "Выберите каталог, содержащий папку JUPITER");
    TARGET_BROWSE = make_control_ex(
        0,
        "BUTTON",
        "Обзор…",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_TARGET_BROWSE,
    );

    PATCH_LABEL = make_static(hwnd, "Архив обновления", 0);
    PATCH_EDIT = make_control_ex(
        WS_EX_CLIENTEDGE,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        hwnd,
        ID_PATCH,
    );
    set_cue_banner(PATCH_EDIT, "Выберите ZIP-файл обновления Jupiter");
    PATCH_BROWSE = make_control_ex(
        0,
        "BUTTON",
        "Обзор…",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_PATCH_BROWSE,
    );

    INSTALL_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Установить обновление",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        hwnd,
        ID_INSTALL,
    );
    FORCE_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Принудительная установка",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_FORCE,
    );
    FORCE_HELP = make_control_ex(
        0,
        "BUTTON",
        "?",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_FORCE_HELP,
    );
    CLI_HELP = make_control_ex(
        0,
        "BUTTON",
        "CLI",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_CLI_HELP,
    );
    BACKUP_ONLY_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Только бэкап",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BACKUP_ONLY,
    );
    NO_BACKUP_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Установить без бэкапа",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_NO_BACKUP,
    );
    DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_DELETE_BACKUPS,
    );
    ACTION_STATUS = make_static(hwnd, "Выберите установку Jupiter\r\nи ZIP-патч.", SS_LEFT);

    INFO_TITLE = make_static(hwnd, "Информация", 0);
    TARGET_INFO_TITLE = make_static(hwnd, "Установка Jupiter", 0);
    TARGET_STATE = make_static(hwnd, "Выберите каталог установки Jupiter", SS_ENDELLIPSIS);
    TARGET_VERSION_KEY = make_static(hwnd, "Domino8.exe", 0);
    TARGET_VERSION_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);
    TARGET_UPDATE_KEY = make_static(hwnd, "Установленный патч", 0);
    TARGET_UPDATE_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);
    TARGET_STRUCTURE_KEY = make_static(hwnd, "Структура", 0);
    TARGET_STRUCTURE_VALUE = make_static(hwnd, "BIN / PROJECT / config", SS_ENDELLIPSIS);

    PATCH_INFO_TITLE = make_static(hwnd, "Архив обновления", 0);
    PATCH_STATE = make_static(hwnd, "Выберите ZIP-архив обновления", SS_ENDELLIPSIS);
    PATCH_NAME_KEY = make_static(hwnd, "Имя файла", 0);
    PATCH_NAME_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);
    PATCH_DATE_KEY = make_static(hwnd, "Дата обновления", 0);
    PATCH_DATE_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);
    PATCH_SIZE_KEY = make_static(hwnd, "Размер", 0);
    PATCH_SIZE_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);

    BATCH_PATCH_LABEL = make_static(hwnd, "Архив обновления", 0);
    BATCH_PATCH_EDIT = make_control_ex(
        WS_EX_CLIENTEDGE,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
        hwnd,
        ID_BATCH_PATCH,
    );
    set_cue_banner(
        BATCH_PATCH_EDIT,
        "Выберите ZIP-файл для всех выбранных установок",
    );
    BATCH_PATCH_BROWSE = make_control_ex(
        0,
        "BUTTON",
        "Обзор…",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_PATCH_BROWSE,
    );
    BATCH_PATCH_INFO = make_static(
        hwnd,
        "Выберите ZIP-архив обновления Jupiter",
        SS_ENDELLIPSIS,
    );
    BATCH_REFRESH_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Обновить список",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_REFRESH,
    );
    BATCH_SELECT_ALL_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Выбрать все",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_SELECT_ALL,
    );
    BATCH_CLEAR_ALL_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Снять все",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_CLEAR_ALL,
    );
    BATCH_LIST_TITLE = make_static(hwnd, "Установки Jupiter", 0);
    BATCH_LIST = make_control_ex(
        WS_EX_CLIENTEDGE,
        "LISTBOX",
        "",
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WS_VSCROLL
            | LBS_NOTIFY
            | LBS_MULTIPLESEL
            | LBS_NOINTEGRALHEIGHT
            | LBS_OWNERDRAWFIXED
            | LBS_HASSTRINGS,
        hwnd,
        ID_BATCH_LIST,
    );
    SendMessageW(BATCH_LIST, LB_SETITEMHEIGHT, 0, s(27) as LPARAM);
    BATCH_FORCE_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Принудительная установка",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_FORCE,
    );
    BATCH_FORCE_HELP = make_control_ex(
        0,
        "BUTTON",
        "?",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_FORCE_HELP,
    );
    BATCH_CLI_HELP = make_control_ex(
        0,
        "BUTTON",
        "CLI",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_BATCH_CLI_HELP,
    );
    BATCH_BACKUP_ONLY_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Только бэкап",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_BACKUP_ONLY,
    );
    BATCH_NO_BACKUP_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Установить без бэкапа",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_NO_BACKUP,
    );
    BATCH_DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_DELETE_BACKUPS,
    );
    BATCH_INSTALL_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Обновить выбранные",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
        hwnd,
        ID_BATCH_INSTALL,
    );
    BATCH_ACTION_STATUS = make_static(hwnd, "Поиск установок Jupiter…", SS_LEFT);

    LOG_TITLE = make_static(hwnd, "Лог выполнения", 0);
    CLEAR_LOG_BUTTON = make_control_ex(
        0,
        "BUTTON",
        "Очистить лог",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
        hwnd,
        ID_CLEAR_LOG,
    );
    LOG_EDIT = make_control_ex(
        WS_EX_CLIENTEDGE,
        "EDIT",
        "",
        WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY | WS_VSCROLL,
        hwnd,
        0,
    );

    for handle in [
        TARGET_LABEL,
        PATCH_LABEL,
        INFO_TITLE,
        TARGET_INFO_TITLE,
        PATCH_INFO_TITLE,
        BATCH_PATCH_LABEL,
        BATCH_LIST_TITLE,
        LOG_TITLE,
    ] {
        apply_font(handle, HEADING_FONT);
    }
    apply_font(LOG_EDIT, LOG_FONT);

    show_controls(&batch_controls(), false);
    ShowWindow(BATCH_ACTION_STATUS, SW_HIDE);
}

unsafe fn static_background(control: HWND) -> (COLORREF, HBRUSH) {
    if control == ACTION_STATUS || control == BATCH_ACTION_STATUS {
        (rgb(248, 250, 252), MAIN_BRUSH)
    } else if control == INFO_TITLE
        || control == TARGET_INFO_TITLE
        || control == TARGET_STATE
        || control == TARGET_VERSION_KEY
        || control == TARGET_VERSION_VALUE
        || control == TARGET_UPDATE_KEY
        || control == TARGET_UPDATE_VALUE
        || control == TARGET_STRUCTURE_KEY
        || control == TARGET_STRUCTURE_VALUE
        || control == PATCH_INFO_TITLE
        || control == PATCH_STATE
        || control == PATCH_NAME_KEY
        || control == PATCH_NAME_VALUE
        || control == PATCH_DATE_KEY
        || control == PATCH_DATE_VALUE
        || control == PATCH_SIZE_KEY
        || control == PATCH_SIZE_VALUE
        || control == BATCH_LIST_TITLE
        || control == LOG_TITLE
    {
        (rgb(255, 255, 255), CARD_BRUSH)
    } else {
        (rgb(248, 250, 252), MAIN_BRUSH)
    }
}

unsafe fn register_dialog_class(instance: HINSTANCE) {
    if DIALOG_CLASS_REGISTERED {
        return;
    }
    let class = w("JPatch2StyledDialogV230");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(dialog_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: LoadIconW(instance, MAKEINTRESOURCEW(1)),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
    };
    if RegisterClassW(&wc) != 0 {
        DIALOG_CLASS_REGISTERED = true;
    }
}
unsafe fn show_app_dialog(owner: HWND, title: &str, message: &str, kind: i32, show_log: bool) {
    DIALOG_KIND = kind;
    let instance = GetModuleHandleW(null());
    register_dialog_class(instance);
    let class = w("JPatch2StyledDialogV230");
    let style = WS_CAPTION | WS_SYSMENU | WS_POPUP;
    let ex = WS_EX_DLGMODALFRAME;
    let long_dialog = message.chars().count() > 150 || message.contains("JPatch2.exe");
    let client_w = s(if long_dialog { 680 } else { 560 });
    let client_h = s(if long_dialog { 430 } else { 310 });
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

    let ok = make_control_ex(
        0,
        "BUTTON",
        "OK",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON,
        dialog,
        ID_DIALOG_OK,
    );
    move_window(
        ok,
        RectI {
            x: client_w - s(126),
            y: client_h - s(50),
            w: s(90),
            h: s(32),
        },
    );
    if show_log {
        let open_log = make_control_ex(
            0,
            "BUTTON",
            "Открыть лог",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
            dialog,
            ID_DIALOG_LOG,
        );
        move_window(
            open_log,
            RectI {
                x: client_w - s(252),
                y: client_h - s(50),
                w: s(116),
                h: s(32),
            },
        );
    }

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
unsafe extern "system" fn dialog_wndproc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(rgb(255, 255, 255));
            FillRect(hdc, &rc, brush);
            DeleteObject(brush as HGDIOBJ);
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let accent = match DIALOG_KIND {
                1 => rgb(22, 163, 74),
                2 => rgb(220, 38, 38),
                3 => rgb(217, 119, 6),
                _ => rgb(37, 99, 235),
            };
            let brush = CreateSolidBrush(accent);
            let bar = RECT {
                left: 0,
                top: 0,
                right: s(7),
                bottom: rc.bottom,
            };
            FillRect(hdc, &bar, brush);
            DeleteObject(brush as HGDIOBJ);
            EndPaint(hwnd, &ps);
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as winapi::shared::windef::HDC;
            SetBkMode(hdc, OPAQUE as i32);
            SetBkColor(hdc, rgb(255, 255, 255));
            SetTextColor(hdc, rgb(15, 23, 42));
            CARD_BRUSH as LRESULT
        }
        WM_COMMAND => {
            match (wparam & 0xffff) as usize {
                ID_DIALOG_OK => {
                    DestroyWindow(hwnd);
                }
                ID_DIALOG_PRIMARY => {
                    DIALOG_RESULT = 1;
                    DestroyWindow(hwnd);
                }
                ID_DIALOG_SECONDARY => {
                    DIALOG_RESULT = 2;
                    DestroyWindow(hwnd);
                }
                ID_DIALOG_LOG => {
                    if let Ok(exe) = std::env::current_exe() {
                        if let Some(dir) = exe.parent() {
                            let path = dir.join("Log").join("JPatch2.log");
                            let _ = Command::new("notepad.exe").arg(path).spawn();
                        }
                    }
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            if DIALOG_RESULT == 0 {
                DIALOG_RESULT = 2;
            }
            DestroyWindow(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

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
            | if default_primary {
                BS_PUSHBUTTON
            } else {
                BS_DEFPUSHBUTTON
            },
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
            | if default_primary {
                BS_DEFPUSHBUTTON
            } else {
                BS_PUSHBUTTON
            },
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

unsafe fn confirm_no_backup(hwnd: HWND, installation_count: Option<usize>) -> bool {
    let message = match installation_count {
        Some(count) => format!(
            "Без резервной копии будут обновлены установок: {}.\n\nВ случае ошибки автоматическое восстановление исходных файлов будет невозможно.\n\nПродолжить установку без резервной копии?",
            count
        ),
        None => "Резервная копия создаваться не будет.\n\nВ случае ошибки автоматическое восстановление исходных файлов будет невозможно.\n\nПродолжить установку без резервной копии?".to_string(),
    };
    show_choice_dialog(
        hwnd,
        "Установка без резервной копии",
        &message,
        3,
        "Да",
        "Нет",
        false,
    )
}

unsafe fn ask_install_retry(
    hwnd: HWND,
    error: &str,
    backup_verified: bool,
    no_backup: bool,
) -> bool {
    let backup_note = if no_backup {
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
}

unsafe fn show_force_help(hwnd: HWND) {
    show_app_dialog(
        hwnd,
        "Принудительная установка",
        "Принудительная установка разрешает продолжить, если установленный патч не определён: run.ini, секция [common] или LAST_UPDATE отсутствуют либо LAST_UPDATE невозможно разобрать. Также она разрешает установить патч, который не новее текущего.\n\nЕсли run.ini или LAST_UPDATE отсутствует или некорректен, JPatch2 не создаёт и не изменяет run.ini после установки.\n\nПринудительная установка не отключает резервную копию. Установку без резервной копии можно включить отдельной опцией «Установить без бэкапа».\n\nДля командной строки этому режиму соответствует параметр --force.",
        3,
        false,
    );
}
unsafe fn show_cli_help(hwnd: HWND) {
    show_text_dialog(
        hwnd,
        "CLI / обновление и резервное копирование",
        "Разовое обновление:\nJPatch2.exe --target \"C:\\JP\" --patch \"D:\\Updates\\JUPITER 2026-10-12 12-00.zip\"\n\nБез backup:\nJPatch2.exe --target \"C:\\JP\" --patch \"D:\\Updates\\JUPITER 2026-10-12 12-00.zip\" --no-backup\n\nТолько backup:\nJPatch2.exe --target \"C:\\JP\" --backup-only\n\nМассовый backup всех найденных Jupiter:\nJPatch2.exe --all --backup-only\n\n--no-backup явно отключает создание резервной копии и требует подтверждения, если нет --y.\n--delete-backups удаляет предыдущие backup JPatch2 только после успешной проверки нового и несовместим с --no-backup.\n--y автоматически подтверждает массовую операцию или предупреждение --no-backup.\n--force включает принудительную установку патча.\n--silent отключает финальное ожидание нажатия клавиши.\n\nКоды выхода: 0 — успешно; 2 — ошибка параметров; 10 — ошибка операции (в массовом режиме — если хотя бы одна установка завершилась ошибкой).",
    );
}

unsafe fn draw_owner_button(
    item: &DRAWITEMSTRUCT,
    fill: COLORREF,
    border: COLORREF,
    caption: &str,
    text_color: COLORREF,
) {
    let rect = RectI {
        x: item.rcItem.left,
        y: item.rcItem.top,
        w: item.rcItem.right - item.rcItem.left,
        h: item.rcItem.bottom - item.rcItem.top,
    };
    draw_card(item.hDC, rect, fill, border, s(9));
    SetBkMode(item.hDC, OPAQUE as i32);
    SetBkColor(item.hDC, fill);
    SetTextColor(item.hDC, text_color);
    let old_font = SelectObject(item.hDC, HEADING_FONT as HGDIOBJ);
    let mut text_rect = item.rcItem;
    DrawTextW(
        item.hDC,
        w(caption).as_ptr(),
        -1,
        &mut text_rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    SelectObject(item.hDC, old_font);
}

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

unsafe fn post_batch_status(hwnd: HWND, index: usize, kind: i32, text: String) {
    let payload = Box::new(BatchStatusPayload { index, kind, text });
    let ptr = Box::into_raw(payload);
    if PostMessageW(hwnd, WM_APP_BATCH_STATUS, 0, ptr as LPARAM) == 0 {
        drop(Box::from_raw(ptr));
    }
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            CURRENT_DPI = system_dpi();
            GUI_FONT = make_font("Segoe UI Variable Text", 15, FW_NORMAL);
            HEADING_FONT = make_font("Segoe UI Variable Text", 16, 600);
            LOG_FONT = make_font("Consolas", 13, FW_NORMAL);
            MAIN_BRUSH = CreateSolidBrush(rgb(248, 250, 252));
            CARD_BRUSH = CreateSolidBrush(rgb(255, 255, 255));
            ACTION_BRUSH = CreateSolidBrush(rgb(244, 248, 255));
            create_controls(hwnd);
            layout_controls(hwnd);
            refresh_action_state();
            auto_detect_target();
            set_active_tab(hwnd, 0);
            RedrawWindow(
                hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
            0
        }
        WM_SIZE => {
            if !TARGET_EDIT.is_null() {
                layout_controls(hwnd);
            }
            0
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            let (mw, mh) = outer_size_for_client(s(900), s(700));
            mmi.ptMinTrackSize.x = mw;
            mmi.ptMinTrackSize.y = mh;
            0
        }
        WM_ERASEBKGND => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            FillRect(hdc, &rc, MAIN_BRUSH);
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let layout = current_layout(hwnd);
            draw_card(
                hdc,
                layout.action_card,
                rgb(244, 248, 255),
                rgb(218, 229, 246),
                s(14),
            );
            draw_card(
                hdc,
                layout.info_card,
                rgb(255, 255, 255),
                rgb(226, 232, 240),
                s(14),
            );
            draw_card(
                hdc,
                layout.log_card,
                rgb(255, 255, 255),
                rgb(226, 232, 240),
                s(14),
            );
            if ACTIVE_TAB == 0 {
                let divider_x = layout.info_card.x + layout.info_card.w / 2;
                draw_divider(
                    hdc,
                    divider_x,
                    layout.info_card.y + s(55),
                    layout.info_card.bottom() - s(20),
                );
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            let item = &*(lparam as *const DRAWITEMSTRUCT);
            let disabled = (item.itemState & ODS_DISABLED) != 0;
            let pressed = (item.itemState & ODS_SELECTED) != 0;
            match item.CtlID as usize {
                ID_INSTALL => {
                    let (base, pressed_color) = match INSTALL_RESULT_KIND {
                        2 => (rgb(22, 163, 74), rgb(21, 128, 61)),
                        3 => (rgb(220, 38, 38), rgb(185, 28, 28)),
                        _ => (rgb(37, 99, 235), rgb(29, 78, 216)),
                    };
                    let fill = if disabled {
                        rgb(203, 213, 225)
                    } else if pressed {
                        pressed_color
                    } else {
                        base
                    };
                    draw_owner_button(
                        item,
                        fill,
                        if disabled { rgb(203, 213, 225) } else { base },
                        &text(INSTALL_BUTTON),
                        rgb(255, 255, 255),
                    );
                    1
                }
                ID_BATCH_INSTALL => {
                    let (base, pressed_color) = match BATCH_RESULT_KIND {
                        2 => (rgb(22, 163, 74), rgb(21, 128, 61)),
                        3 => (rgb(220, 38, 38), rgb(185, 28, 28)),
                        _ => (rgb(37, 99, 235), rgb(29, 78, 216)),
                    };
                    let fill = if disabled {
                        rgb(203, 213, 225)
                    } else if pressed {
                        pressed_color
                    } else {
                        base
                    };
                    draw_owner_button(
                        item,
                        fill,
                        if disabled { rgb(203, 213, 225) } else { base },
                        &text(BATCH_INSTALL_BUTTON),
                        rgb(255, 255, 255),
                    );
                    1
                }
                ID_BATCH_LIST => draw_batch_list_item(item),
                ID_TAB_SINGLE | ID_TAB_BATCH => {
                    let active = (item.CtlID as usize == ID_TAB_SINGLE && ACTIVE_TAB == 0)
                        || (item.CtlID as usize == ID_TAB_BATCH && ACTIVE_TAB == 1);
                    let fill = if active {
                        rgb(37, 99, 235)
                    } else if pressed {
                        rgb(226, 232, 240)
                    } else {
                        rgb(255, 255, 255)
                    };
                    let border = if active {
                        rgb(37, 99, 235)
                    } else {
                        rgb(203, 213, 225)
                    };
                    let color = if active {
                        rgb(255, 255, 255)
                    } else {
                        rgb(51, 65, 85)
                    };
                    draw_owner_button(
                        item,
                        fill,
                        border,
                        if item.CtlID as usize == ID_TAB_SINGLE {
                            "Разовое обновление"
                        } else {
                            "Массовое обновление"
                        },
                        color,
                    );
                    1
                }
                _ => 0,
            }
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let control = lparam as HWND;
            let (background, brush) = static_background(control);
            SetBkMode(hdc, OPAQUE as i32);
            SetBkColor(hdc, background);
            let color = if control == TARGET_VERSION_KEY
                || control == TARGET_UPDATE_KEY
                || control == TARGET_STRUCTURE_KEY
                || control == PATCH_NAME_KEY
                || control == PATCH_DATE_KEY
                || control == PATCH_SIZE_KEY
            {
                rgb(100, 116, 139)
            } else if control == TARGET_STATE {
                match TARGET_STATE_KIND {
                    1 => rgb(22, 145, 67),
                    2 => rgb(190, 48, 48),
                    _ => rgb(100, 116, 139),
                }
            } else if control == PATCH_STATE {
                match PATCH_STATE_KIND {
                    1 => rgb(22, 145, 67),
                    2 => rgb(190, 48, 48),
                    _ => rgb(100, 116, 139),
                }
            } else if control == TARGET_UPDATE_VALUE && !TARGET_LAST_UPDATE_VALID {
                rgb(190, 108, 0)
            } else if control == ACTION_STATUS {
                match ACTION_STATE_KIND {
                    1 => rgb(22, 145, 67),
                    2 => rgb(37, 99, 235),
                    3 => rgb(190, 108, 0),
                    _ => rgb(100, 116, 139),
                }
            } else if control == BATCH_ACTION_STATUS {
                match BATCH_ACTION_STATE_KIND {
                    1 => rgb(22, 145, 67),
                    2 => rgb(37, 99, 235),
                    3 => rgb(190, 108, 0),
                    _ => rgb(100, 116, 139),
                }
            } else if control == BATCH_PATCH_INFO {
                if BATCH_PATCH_VALID {
                    rgb(22, 145, 67)
                } else {
                    rgb(100, 116, 139)
                }
            } else {
                rgb(15, 23, 42)
            };
            SetTextColor(hdc, color);
            brush as LRESULT
        }
        WM_CTLCOLORBTN => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let control = lparam as HWND;
            if control == FORCE_CHECK
                || control == BATCH_FORCE_CHECK
                || control == BACKUP_ONLY_CHECK
                || control == DELETE_BACKUPS_CHECK
                || control == NO_BACKUP_CHECK
                || control == BATCH_BACKUP_ONLY_CHECK
                || control == BATCH_DELETE_BACKUPS_CHECK
                || control == BATCH_NO_BACKUP_CHECK
            {
                SetBkMode(hdc, OPAQUE as i32);
                SetBkColor(hdc, rgb(244, 248, 255));
                SetTextColor(hdc, rgb(15, 23, 42));
                return ACTION_BRUSH as LRESULT;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as usize;
            let notify = ((wparam >> 16) & 0xffff) as UINT;
            match id {
                ID_TAB_SINGLE => set_active_tab(hwnd, 0),
                ID_TAB_BATCH => set_active_tab(hwnd, 1),
                ID_TARGET_BROWSE => {
                    reset_install_result();
                    if let Some(path) = browse_folder(hwnd) {
                        SetWindowTextW(TARGET_EDIT, w(&path.to_string_lossy()).as_ptr());
                        refresh_target();
                    }
                }
                ID_PATCH_BROWSE => {
                    reset_install_result();
                    if let Some(path) = browse_zip(hwnd) {
                        SetWindowTextW(PATCH_EDIT, w(&path.to_string_lossy()).as_ptr());
                        refresh_patch();
                    }
                }
                ID_TARGET if notify == EN_CHANGE as UINT => {
                    reset_install_result();
                    TARGET_VALID = false;
                    refresh_action_state();
                }
                ID_PATCH if notify == EN_CHANGE as UINT => {
                    reset_install_result();
                    PATCH_VALID = false;
                    refresh_action_state();
                }
                ID_TARGET if notify == EN_KILLFOCUS as UINT => refresh_target(),
                ID_PATCH if notify == EN_KILLFOCUS as UINT => refresh_patch(),
                ID_FORCE => {
                    reset_install_result();
                    refresh_action_state();
                }
                ID_BACKUP_ONLY => {
                    reset_install_result();
                    if backup_only_checked() {
                        SendMessageW(FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(NO_BACKUP_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    refresh_action_state();
                }
                ID_NO_BACKUP => {
                    reset_install_result();
                    if no_backup_checked() {
                        SendMessageW(BACKUP_ONLY_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(
                            DELETE_BACKUPS_CHECK,
                            BM_SETCHECK,
                            BST_UNCHECKED as WPARAM,
                            0,
                        );
                    }
                    refresh_action_state();
                }
                ID_DELETE_BACKUPS => {
                    reset_install_result();
                    refresh_action_state();
                }
                ID_FORCE_HELP => show_force_help(hwnd),
                ID_CLI_HELP => show_cli_help(hwnd),
                ID_CLEAR_LOG => clear_log(),
                ID_INSTALL => {
                    refresh_target();
                    let backup_only = backup_only_checked();
                    if !backup_only {
                        refresh_patch();
                    }
                    if !TARGET_VALID || (!backup_only && !PATCH_VALID) {
                        show_app_dialog(
                            hwnd,
                            "Проверьте параметры",
                            if backup_only {
                                "Проверьте директорию Jupiter."
                            } else {
                                "Проверьте директорию Jupiter и архив обновления."
                            },
                            3,
                            false,
                        );
                        return 0;
                    }
                    let target = PathBuf::from(text(TARGET_EDIT).trim());
                    let patch = if backup_only {
                        None
                    } else {
                        Some(PathBuf::from(text(PATCH_EDIT).trim()))
                    };
                    let force = !backup_only && force_checked();
                    let no_backup = !backup_only && no_backup_checked();
                    let delete_previous_backups = !no_backup && delete_backups_checked();
                    if no_backup && !confirm_no_backup(hwnd, None) {
                        return 0;
                    }
                    clear_log();
                    set_single_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink =
                            Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe()
                            .unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() {
                            logger.warn(warn);
                        }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info(if backup_only {
                            "Режим: GUI / разовый backup"
                        } else {
                            "Режим: GUI / разовое обновление"
                        });
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let options = InstallOptions {
                            target,
                            patch,
                            force,
                            backup_only,
                            no_backup,
                            delete_previous_backups,
                        };
                        let result = if backup_only {
                            updater::run_update(&options, &logger)
                        } else {
                            updater::run_update_with_retry(
                                &options,
                                &logger,
                                |error, backup_verified| unsafe {
                                    ask_install_retry(hwnd, error, backup_verified, no_backup)
                                },
                            )
                        };
                        let (code, message) = match result {
                            Ok(()) => (
                                0usize,
                                if backup_only {
                                    "Резервная копия Jupiter создана и проверена успешно"
                                        .to_string()
                                } else if no_backup {
                                    "Обновление Jupiter завершено успешно. Резервная копия не создавалась."
                                        .to_string()
                                } else {
                                    "Обновление Jupiter завершено успешно".to_string()
                                },
                            ),
                            Err(error) => {
                                logger.error(&error);
                                (1usize, error)
                            }
                        };
                        let boxed = Box::new(w(&message));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_DONE, code, ptr as LPARAM) == 0 {
                            drop(Box::from_raw(ptr));
                        }
                    });
                }

                ID_BATCH_PATCH_BROWSE => {
                    reset_batch_result();
                    if let Some(path) = browse_zip(hwnd) {
                        SetWindowTextW(BATCH_PATCH_EDIT, w(&path.to_string_lossy()).as_ptr());
                        refresh_batch_patch();
                    }
                }
                ID_BATCH_PATCH if notify == EN_CHANGE as UINT => {
                    reset_batch_result();
                    BATCH_PATCH_VALID = false;
                    refresh_batch_action_state();
                }
                ID_BATCH_PATCH if notify == EN_KILLFOCUS as UINT => refresh_batch_patch(),
                ID_BATCH_REFRESH => {
                    reset_batch_result();
                    refresh_batch_installations();
                }
                ID_BATCH_SELECT_ALL => {
                    reset_batch_result();
                    set_batch_selection(true);
                }
                ID_BATCH_CLEAR_ALL => {
                    reset_batch_result();
                    set_batch_selection(false);
                }
                ID_BATCH_LIST if notify == LBN_SELCHANGE as UINT => {
                    reset_batch_result();
                    sync_batch_selection_from_list();
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_FORCE => {
                    reset_batch_result();
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_BACKUP_ONLY => {
                    reset_batch_result();
                    if batch_backup_only_checked() {
                        SendMessageW(BATCH_FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(
                            BATCH_NO_BACKUP_CHECK,
                            BM_SETCHECK,
                            BST_UNCHECKED as WPARAM,
                            0,
                        );
                    }
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_NO_BACKUP => {
                    reset_batch_result();
                    if batch_no_backup_checked() {
                        SendMessageW(
                            BATCH_BACKUP_ONLY_CHECK,
                            BM_SETCHECK,
                            BST_UNCHECKED as WPARAM,
                            0,
                        );
                        SendMessageW(
                            BATCH_DELETE_BACKUPS_CHECK,
                            BM_SETCHECK,
                            BST_UNCHECKED as WPARAM,
                            0,
                        );
                    }
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_DELETE_BACKUPS => {
                    reset_batch_result();
                    refresh_batch_action_state();
                }
                ID_BATCH_FORCE_HELP => show_force_help(hwnd),
                ID_BATCH_CLI_HELP => show_cli_help(hwnd),
                ID_BATCH_INSTALL => {
                    let backup_only = batch_backup_only_checked();
                    if !backup_only {
                        refresh_batch_patch();
                    }
                    sync_batch_selection_from_list();
                    if !backup_only && !BATCH_PATCH_VALID {
                        show_app_dialog(
                            hwnd,
                            "Проверьте параметры",
                            "Выберите корректный ZIP-архив обновления.",
                            3,
                            false,
                        );
                        return 0;
                    }
                    let selected: Vec<(usize, PathBuf)> = batch_items()
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| item.selected)
                        .map(|(index, item)| (index, item.target.clone()))
                        .collect();
                    if selected.is_empty() {
                        show_app_dialog(
                            hwnd,
                            "Нет выбранных установок",
                            if backup_only {
                                "Выберите хотя бы одну установку Jupiter для резервного копирования."
                            } else {
                                "Выберите хотя бы одну установку Jupiter для обновления."
                            },
                            3,
                            false,
                        );
                        return 0;
                    }
                    let patch = if backup_only {
                        None
                    } else {
                        Some(PathBuf::from(text(BATCH_PATCH_EDIT).trim()))
                    };
                    let force = !backup_only && batch_force_checked();
                    let no_backup = !backup_only && batch_no_backup_checked();
                    let delete_previous_backups = !no_backup && batch_delete_backups_checked();
                    if no_backup && !confirm_no_backup(hwnd, Some(selected.len())) {
                        return 0;
                    }
                    for (index, item) in batch_items().iter_mut().enumerate() {
                        if item.selected {
                            item.status = "В очереди".to_string();
                        } else {
                            item.status = "Пропущено".to_string();
                        }
                        if selected
                            .iter()
                            .all(|(selected_index, _)| *selected_index != index)
                        {
                            item.selected = false;
                        }
                    }
                    render_batch_list();
                    clear_log();
                    set_batch_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink: LogSink =
                            Arc::new(move |line| post_log(hwnd_value as HWND, line));
                        let exe = std::env::current_exe()
                            .unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() {
                            logger.warn(warn);
                        }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info(if backup_only {
                            "Режим: GUI / массовый backup"
                        } else {
                            "Режим: GUI / массовое обновление"
                        });
                        logger.info(format!("Лог запуска: {}", logger.path().display()));
                        let total = selected.len();
                        let mut success = 0usize;
                        let mut errors = 0usize;
                        for (position, (row_index, target)) in selected.into_iter().enumerate() {
                            let n = position + 1;
                            post_batch_status(
                                hwnd,
                                row_index,
                                1,
                                if backup_only {
                                    format!("Бэкап [{}/{}]", n, total)
                                } else {
                                    format!("Обновляется [{}/{}]", n, total)
                                },
                            );
                            logger.info(format!(
                                "========== [{}/{}] {} ==========",
                                n,
                                total,
                                target.display()
                            ));
                            let options = InstallOptions {
                                target: target.clone(),
                                patch: patch.clone(),
                                force,
                                backup_only,
                                no_backup,
                                delete_previous_backups,
                            };
                            let result = if backup_only {
                                updater::run_update(&options, &logger)
                            } else {
                                updater::run_update_with_retry(
                                    &options,
                                    &logger,
                                    |error, backup_verified| unsafe {
                                        ask_install_retry(hwnd, error, backup_verified, no_backup)
                                    },
                                )
                            };
                            match result {
                                Ok(()) => {
                                    success += 1;
                                    logger.success(format!(
                                        "[{}/{}] {}: успешно",
                                        n,
                                        total,
                                        target.display()
                                    ));
                                    post_batch_status(
                                        hwnd,
                                        row_index,
                                        2,
                                        if backup_only {
                                            "Бэкап создан".to_string()
                                        } else {
                                            "Успешно".to_string()
                                        },
                                    );
                                }
                                Err(error) => {
                                    errors += 1;
                                    logger.error(format!(
                                        "[{}/{}] {}: {}",
                                        n,
                                        total,
                                        target.display(),
                                        error
                                    ));
                                    post_batch_status(
                                        hwnd,
                                        row_index,
                                        3,
                                        format!("Ошибка: {}", gui_error_text(&error)),
                                    );
                                }
                            }
                        }
                        let operation = if backup_only {
                            "Массовое резервное копирование"
                        } else {
                            "Массовое обновление"
                        };
                        let summary = if no_backup && !backup_only {
                            format!(
                                "{} завершено. Успешно: {}, ошибок: {}. Резервные копии: отключены",
                                operation, success, errors
                            )
                        } else {
                            format!(
                                "{} завершено. Успешно: {}, ошибок: {}",
                                operation, success, errors
                            )
                        };
                        if errors == 0 {
                            logger.success(&summary);
                        } else {
                            logger.warn(&summary);
                        }
                        let boxed = Box::new(w(&summary));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_BATCH_DONE, errors as WPARAM, ptr as LPARAM)
                            == 0
                        {
                            drop(Box::from_raw(ptr));
                        }
                    });
                }
                _ => {}
            }
            0
        }
        WM_APP_LOG => {
            if lparam != 0 {
                let line = Box::from_raw(lparam as *mut Vec<u16>);
                append_log(&line);
            }
            0
        }
        WM_APP_DONE => {
            set_single_working_state(false);
            let backup_only = backup_only_checked();
            let boxed = Box::from_raw(lparam as *mut Vec<u16>);
            let n = boxed.iter().position(|&v| v == 0).unwrap_or(boxed.len());
            let message = String::from_utf16_lossy(&boxed[..n]);
            if wparam == 0 {
                refresh_target();
                INSTALL_RESULT_KIND = 2;
                ACTION_STATE_KIND = 1;
                set_text(
                    ACTION_STATUS,
                    if backup_only {
                        "Резервная копия создана успешно"
                    } else if no_backup_checked() {
                        "Обновление установлено без резервной копии"
                    } else {
                        "Обновление установлено успешно"
                    },
                );
                redraw(INSTALL_BUTTON);
                show_app_dialog(
                    hwnd,
                    if backup_only {
                        "Резервное копирование завершено"
                    } else {
                        "Обновление завершено"
                    },
                    &message,
                    1,
                    false,
                );
            } else {
                INSTALL_RESULT_KIND = 3;
                ACTION_STATE_KIND = 3;
                set_text(ACTION_STATUS, "Ошибка операции.\r\nПодробности в логе.");
                redraw(INSTALL_BUTTON);
                let display_message = gui_error_text(&message);
                show_app_dialog(hwnd, "Ошибка операции", &display_message, 2, true);
            }
            0
        }
        WM_APP_BATCH_STATUS => {
            if lparam != 0 {
                let payload = Box::from_raw(lparam as *mut BatchStatusPayload);
                if let Some(item) = batch_items().get_mut(payload.index) {
                    item.status = payload.text.clone();
                }
                render_batch_list();
                if payload.kind == 3 {
                    BATCH_ACTION_STATE_KIND = 3;
                } else {
                    BATCH_ACTION_STATE_KIND = 2;
                }
            }
            0
        }
        WM_APP_BATCH_DONE => {
            set_batch_working_state(false);
            let boxed = Box::from_raw(lparam as *mut Vec<u16>);
            let n = boxed.iter().position(|&v| v == 0).unwrap_or(boxed.len());
            let message = String::from_utf16_lossy(&boxed[..n]);
            if wparam == 0 {
                BATCH_RESULT_KIND = 2;
                BATCH_ACTION_STATE_KIND = 1;
                set_text(BATCH_ACTION_STATUS, &message);
                redraw(BATCH_INSTALL_BUTTON);
                show_app_dialog(
                    hwnd,
                    if batch_backup_only_checked() {
                        "Массовое резервное копирование завершено"
                    } else {
                        "Массовое обновление завершено"
                    },
                    &message,
                    1,
                    false,
                );
            } else {
                BATCH_RESULT_KIND = 3;
                BATCH_ACTION_STATE_KIND = 3;
                set_text(BATCH_ACTION_STATUS, &message);
                redraw(BATCH_INSTALL_BUTTON);
                show_app_dialog(
                    hwnd,
                    if batch_backup_only_checked() {
                        "Массовое резервное копирование завершено с ошибками"
                    } else {
                        "Массовое обновление завершено с ошибками"
                    },
                    &message,
                    2,
                    true,
                );
            }
            0
        }
        WM_CLOSE => {
            if UPDATING {
                show_app_dialog(
                    hwnd,
                    "Операция выполняется",
                    "Закрытие JPatch2 до завершения операции недоступно.",
                    3,
                    false,
                );
                return 0;
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if !BATCH_ITEMS_PTR.is_null() {
                drop(Box::from_raw(BATCH_ITEMS_PTR));
                BATCH_ITEMS_PTR = null_mut();
            }
            if !GUI_FONT.is_null() {
                DeleteObject(GUI_FONT as HGDIOBJ);
            }
            if !HEADING_FONT.is_null() {
                DeleteObject(HEADING_FONT as HGDIOBJ);
            }
            if !LOG_FONT.is_null() {
                DeleteObject(LOG_FONT as HGDIOBJ);
            }
            if !MAIN_BRUSH.is_null() {
                DeleteObject(MAIN_BRUSH as HGDIOBJ);
            }
            if !CARD_BRUSH.is_null() {
                DeleteObject(CARD_BRUSH as HGDIOBJ);
            }
            if !ACTION_BRUSH.is_null() {
                DeleteObject(ACTION_BRUSH as HGDIOBJ);
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() -> Result<(), String> {
    unsafe {
        CURRENT_DPI = system_dpi();
        let instance: HINSTANCE = GetModuleHandleW(null());
        let class = w("JPatch2MainWindowV230");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, MAKEINTRESOURCEW(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return Err("Не удалось зарегистрировать класс окна".to_string());
        }
        let client_w = scale_for_dpi(1020, CURRENT_DPI);
        let client_h = scale_for_dpi(780, CURRENT_DPI);
        let (width, height) = outer_size_for_client(client_w, client_h);
        let title = format!("JPatch2 {}", env!("CARGO_PKG_VERSION"));
        let (x, y) = centered_work_area_position(width, height);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            w(&title).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            return Err("Не удалось создать окно JPatch2".to_string());
        }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&mut msg);
            DispatchMessageW(&mut msg);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_fits_common_windows_scaling() {
        for dpi in [96u32, 120u32, 144u32] {
            let width = scale_for_dpi(1020, dpi);
            let height = scale_for_dpi(740, dpi);
            let layout = layout_for_size(width, height, dpi);
            assert!(layout.top_left.x >= layout.margin);
            assert!(layout.top_left.right() + layout.gap <= layout.action_card.x);
            assert!(layout.action_card.right() <= layout.client_w - layout.margin + 1);
            assert!(layout.info_card.right() <= layout.client_w - layout.margin + 1);
            assert!(layout.log_card.right() <= layout.client_w - layout.margin + 1);
            assert!(layout.log_card.bottom() <= layout.client_h - layout.margin + 1);
            assert!(layout.top_left.w >= scale_for_dpi(460, dpi));
            assert!(layout.log_card.h >= scale_for_dpi(150, dpi));
        }
    }

    #[test]
    fn minimum_layout_does_not_overlap() {
        for dpi in [96u32, 120u32, 144u32] {
            let width = scale_for_dpi(900, dpi);
            let height = scale_for_dpi(700, dpi);
            let layout = layout_for_size(width, height, dpi);
            assert!(layout.top_left.right() < layout.action_card.x);
            assert!(layout.info_card.y >= layout.top_left.bottom());
            assert!(layout.log_card.y >= layout.info_card.bottom());
            assert!(layout.log_card.bottom() <= layout.client_h - layout.margin + 1);
        }
    }
}
