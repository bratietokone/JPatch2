use crate::logging::{LogSink, Logger};
use crate::updater::{self, InstallOptions, PatchInfo, TargetInfo};
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;
use winapi::ctypes::c_void;
use winapi::shared::minwindef::{DWORD, HINSTANCE, LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::{COLORREF, HFONT, HGDIOBJ, HMENU, HWND, RECT};
use winapi::um::commdlg::{GetOpenFileNameW, OPENFILENAMEW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::wingdi::{
    CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, GetDeviceCaps, GetStockObject,
    LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DEFAULT_PITCH, FF_DONTCARE,
    FW_NORMAL, LOGPIXELSX, NULL_BRUSH, OUT_DEFAULT_PRECIS, PS_SOLID, TRANSPARENT,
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

#[link(name = "shell32")]
extern "system" {
    fn SHBrowseForFolderW(lpbi: *const BrowseInfoW) -> *mut c_void;
    fn SHGetPathFromIDListW(pidl: *const c_void, psz_path: *mut u16) -> i32;
}

const ID_TARGET: usize = 1001;
const ID_TARGET_BROWSE: usize = 1002;
const ID_PATCH: usize = 1003;
const ID_PATCH_BROWSE: usize = 1004;
const ID_FORCE: usize = 1005;
const ID_INSTALL: usize = 1006;
const ID_FORCE_HELP: usize = 1007;
const ID_CLEAR_LOG: usize = 1008;
const WM_APP_LOG: UINT = WM_APP + 1;
const WM_APP_DONE: UINT = WM_APP + 2;

static mut TARGET_LABEL: HWND = null_mut();
static mut TARGET_HINT: HWND = null_mut();
static mut TARGET_EDIT: HWND = null_mut();
static mut TARGET_BROWSE: HWND = null_mut();
static mut PATCH_LABEL: HWND = null_mut();
static mut PATCH_HINT: HWND = null_mut();
static mut PATCH_EDIT: HWND = null_mut();
static mut PATCH_BROWSE: HWND = null_mut();
static mut FORCE_CHECK: HWND = null_mut();
static mut FORCE_HELP: HWND = null_mut();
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
static mut LOG_TITLE: HWND = null_mut();
static mut CLEAR_LOG_BUTTON: HWND = null_mut();
static mut LOG_EDIT: HWND = null_mut();
static mut GUI_FONT: HFONT = null_mut();
static mut HEADING_FONT: HFONT = null_mut();
static mut LOG_FONT: HFONT = null_mut();
static mut CURRENT_DPI: u32 = 96;
static mut TARGET_VALID: bool = false;
static mut PATCH_VALID: bool = false;
static mut TARGET_LAST_UPDATE_VALID: bool = true;
static mut UPDATING: bool = false;
static mut TARGET_STATE_KIND: i32 = 0;
static mut PATCH_STATE_KIND: i32 = 0;
static mut ACTION_STATE_KIND: i32 = 0;

#[derive(Copy, Clone, Debug)]
struct RectI { x: i32, y: i32, w: i32, h: i32 }
impl RectI {
    fn right(self) -> i32 { self.x + self.w }
    fn bottom(self) -> i32 { self.y + self.h }
}

#[derive(Copy, Clone, Debug)]
struct Layout {
    client_w: i32,
    client_h: i32,
    margin: i32,
    gap: i32,
    top_left: RectI,
    action_card: RectI,
    info_card: RectI,
    log_card: RectI,
}

fn w(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}
fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    (r as COLORREF) | ((g as COLORREF) << 8) | ((b as COLORREF) << 16)
}
fn scale_for_dpi(value: i32, dpi: u32) -> i32 {
    ((value as i64 * dpi as i64 + 48) / 96) as i32
}
unsafe fn s(value: i32) -> i32 { scale_for_dpi(value, CURRENT_DPI) }

fn layout_for_size(client_w: i32, client_h: i32, dpi: u32) -> Layout {
    let sc = |v| scale_for_dpi(v, dpi);
    let margin = sc(20);
    let gap = sc(16);
    let action_w = sc(280);
    let top_h = sc(174);
    let info_h = sc(184);
    let action_x = client_w - margin - action_w;
    let left_w = (action_x - gap - margin).max(sc(500));
    let top_left = RectI { x: margin, y: margin, w: left_w, h: top_h };
    let action_card = RectI { x: action_x, y: margin, w: action_w, h: top_h };
    let info_y = margin + top_h + gap;
    let info_card = RectI { x: margin, y: info_y, w: client_w - margin * 2, h: info_h };
    let log_y = info_y + info_h + gap;
    let log_h = (client_h - log_y - margin).max(sc(150));
    let log_card = RectI { x: margin, y: log_y, w: client_w - margin * 2, h: log_h };
    Layout { client_w, client_h, margin, gap, top_left, action_card, info_card, log_card }
}

unsafe fn current_layout(hwnd: HWND) -> Layout {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    layout_for_size(rc.right - rc.left, rc.bottom - rc.top, CURRENT_DPI)
}
unsafe fn system_dpi() -> u32 {
    let dc = GetDC(null_mut());
    if dc.is_null() { return 96; }
    let dpi = GetDeviceCaps(dc, LOGPIXELSX);
    ReleaseDC(null_mut(), dc);
    if dpi <= 0 { 96 } else { dpi as u32 }
}
unsafe fn outer_size_for_client(client_w: i32, client_h: i32) -> (i32, i32) {
    let mut rc = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
    AdjustWindowRectEx(&mut rc, WS_OVERLAPPEDWINDOW, 0, 0);
    (rc.right - rc.left, rc.bottom - rc.top)
}

fn text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        let mut b = vec![0u16; n as usize + 1];
        GetWindowTextW(hwnd, b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..n as usize])
    }
}
fn set_text(hwnd: HWND, value: &str) { unsafe { SetWindowTextW(hwnd, w(value).as_ptr()); } }

unsafe fn make_font(face: &str, logical_height: i32, weight: i32) -> HFONT {
    let f = CreateFontW(
        -s(logical_height), 0, 0, 0, weight, 0, 0, 0,
        DEFAULT_CHARSET as DWORD, OUT_DEFAULT_PRECIS as DWORD,
        CLIP_DEFAULT_PRECIS as DWORD, CLEARTYPE_QUALITY as DWORD,
        (DEFAULT_PITCH | FF_DONTCARE) as DWORD, w(face).as_ptr(),
    );
    if f.is_null() { GetStockObject(DEFAULT_GUI_FONT as i32) as HFONT } else { f }
}
unsafe fn apply_font(hwnd: HWND, font: HFONT) { SendMessageW(hwnd, WM_SETFONT, font as WPARAM, 1); }
unsafe fn make_control_ex(ex_style: DWORD, class: &str, value: &str, style: DWORD, parent: HWND, id: usize) -> HWND {
    let h = CreateWindowExW(
        ex_style, w(class).as_ptr(), w(value).as_ptr(), style,
        0, 0, 1, 1, parent, id as HMENU, GetModuleHandleW(null()), null_mut(),
    );
    apply_font(h, GUI_FONT);
    h
}
unsafe fn make_static(parent: HWND, value: &str, style: DWORD) -> HWND {
    make_control_ex(WS_EX_TRANSPARENT, "STATIC", value, WS_CHILD | WS_VISIBLE | SS_NOPREFIX | style, parent, 0)
}
unsafe fn move_window(hwnd: HWND, r: RectI) { MoveWindow(hwnd, r.x, r.y, r.w.max(1), r.h.max(1), 1); }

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
            let n = buffer.iter().position(|&x| x == 0).unwrap_or(0);
            Some(PathBuf::from(String::from_utf16_lossy(&buffer[..n])))
        } else { None }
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
        if pidl.is_null() { return None; }
        let mut path = vec![0u16; 32768];
        let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
        winapi::um::combaseapi::CoTaskMemFree(pidl);
        if ok == 0 { return None; }
        let n = path.iter().position(|&x| x == 0).unwrap_or(0);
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
    } else { format!("{} байт", bytes) }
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
    set_text(TARGET_STATE, &format!("✓ Найдена: {}", info.target.display()));
    set_text(TARGET_VERSION_VALUE, &info.domino_version);
    set_text(TARGET_STRUCTURE_VALUE, "BIN / PROJECT / config   ✓");
    match info.last_update {
        Some(v) => {
            TARGET_LAST_UPDATE_VALID = true;
            set_text(TARGET_UPDATE_VALUE, &v.format("%d.%m.%Y %H:%M:%S").to_string());
        }
        None => {
            TARGET_LAST_UPDATE_VALID = false;
            set_text(TARGET_UPDATE_VALUE, "не определено — потребуется --force");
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
    set_text(PATCH_DATE_VALUE, &info.patch_datetime.format("%d.%m.%Y %H:%M:%S").to_string());
    set_text(PATCH_SIZE_VALUE, &format!("{} ({} байт)", format_bytes(info.size), info.size));
}
unsafe fn force_checked() -> bool {
    SendMessageW(FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn refresh_action_state() {
    if UPDATING {
        ACTION_STATE_KIND = 2;
        set_text(ACTION_STATUS, "Обновление выполняется…");
        EnableWindow(INSTALL_BUTTON, 0);
        return;
    }
    if TARGET_VALID && PATCH_VALID {
        if !TARGET_LAST_UPDATE_VALID && !force_checked() {
            ACTION_STATE_KIND = 3;
            set_text(ACTION_STATUS, "LAST_UPDATE не определён — включите --force");
        } else {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, "Готово к установке");
        }
        EnableWindow(INSTALL_BUTTON, 1);
    } else {
        ACTION_STATE_KIND = 0;
        set_text(ACTION_STATUS, "Выберите корректную установку Jupiter и ZIP-патч");
        EnableWindow(INSTALL_BUTTON, 0);
    }
    InvalidateRect(ACTION_STATUS, null(), 1);
}
unsafe fn refresh_target() {
    let raw = text(TARGET_EDIT);
    if raw.trim().is_empty() {
        set_target_info_empty();
    } else {
        match updater::inspect_target_info(&PathBuf::from(raw.trim())) {
            Ok(info) => set_target_info(&info),
            Err(e) => {
                TARGET_VALID = false;
                TARGET_LAST_UPDATE_VALID = true;
                TARGET_STATE_KIND = 2;
                set_text(TARGET_STATE, &format!("Не найден Jupiter: {}", e));
                set_text(TARGET_VERSION_VALUE, "—");
                set_text(TARGET_UPDATE_VALUE, "—");
                set_text(TARGET_STRUCTURE_VALUE, "BIN / PROJECT / config");
            }
        }
    }
    InvalidateRect(TARGET_STATE, null(), 1);
    InvalidateRect(TARGET_UPDATE_VALUE, null(), 1);
    refresh_action_state();
}
unsafe fn refresh_patch() {
    let raw = text(PATCH_EDIT);
    if raw.trim().is_empty() {
        set_patch_info_empty();
    } else {
        match updater::inspect_patch_info(&PathBuf::from(raw.trim())) {
            Ok(info) => set_patch_info(&info),
            Err(e) => {
                PATCH_VALID = false;
                PATCH_STATE_KIND = 2;
                set_text(PATCH_STATE, &format!("Ошибка архива: {}", e));
                set_text(PATCH_NAME_VALUE, "—");
                set_text(PATCH_DATE_VALUE, "—");
                set_text(PATCH_SIZE_VALUE, "—");
            }
        }
    }
    InvalidateRect(PATCH_STATE, null(), 1);
    refresh_action_state();
}

fn post_log(hwnd: HWND, line: String) {
    let mut value = line;
    value.push_str("\r\n");
    let boxed = Box::new(w(&value));
    let ptr = Box::into_raw(boxed);
    unsafe {
        if PostMessageW(hwnd, WM_APP_LOG, 0, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
    }
}
unsafe fn append_log(line: &[u16]) {
    let end = GetWindowTextLengthW(LOG_EDIT);
    SendMessageW(LOG_EDIT, EM_SETSEL as UINT, end as WPARAM, end as LPARAM);
    SendMessageW(LOG_EDIT, EM_REPLACESEL as UINT, 0, line.as_ptr() as LPARAM);
}
unsafe fn set_working_state(working: bool) {
    UPDATING = working;
    let enabled = if working { 0 } else { 1 };
    EnableWindow(TARGET_EDIT, enabled);
    EnableWindow(TARGET_BROWSE, enabled);
    EnableWindow(PATCH_EDIT, enabled);
    EnableWindow(PATCH_BROWSE, enabled);
    EnableWindow(FORCE_CHECK, enabled);
    EnableWindow(FORCE_HELP, enabled);
    EnableWindow(CLEAR_LOG_BUTTON, enabled);
    set_text(INSTALL_BUTTON, if working { "Установка…" } else { "Установить обновление" });
    refresh_action_state();
}

unsafe fn draw_card(hdc: winapi::shared::windef::HDC, r: RectI, fill: COLORREF, border: COLORREF, radius: i32) {
    let brush = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID as i32, 1, border);
    let old_brush = SelectObject(hdc, brush as HGDIOBJ);
    let old_pen = SelectObject(hdc, pen as HGDIOBJ);
    RoundRect(hdc, r.x, r.y, r.right(), r.bottom(), radius, radius);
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
    let l = current_layout(hwnd);
    let left = l.top_left;
    let action = l.action_card;
    let info = l.info_card;
    let log = l.log_card;
    let browse_w = s(96);
    let row_gap = s(10);
    let edit_h = s(31);
    let label_h = s(24);

    move_window(TARGET_LABEL, RectI { x: left.x, y: left.y + s(2), w: s(150), h: label_h });
    move_window(TARGET_HINT, RectI { x: left.x + s(154), y: left.y + s(2), w: left.w - s(154), h: label_h });
    move_window(TARGET_EDIT, RectI { x: left.x, y: left.y + s(30), w: left.w - browse_w - row_gap, h: edit_h });
    move_window(TARGET_BROWSE, RectI { x: left.right() - browse_w, y: left.y + s(29), w: browse_w, h: s(33) });
    move_window(PATCH_LABEL, RectI { x: left.x, y: left.y + s(88), w: s(165), h: label_h });
    move_window(PATCH_HINT, RectI { x: left.x + s(169), y: left.y + s(88), w: left.w - s(169), h: label_h });
    move_window(PATCH_EDIT, RectI { x: left.x, y: left.y + s(116), w: left.w - browse_w - row_gap, h: edit_h });
    move_window(PATCH_BROWSE, RectI { x: left.right() - browse_w, y: left.y + s(115), w: browse_w, h: s(33) });

    move_window(INSTALL_BUTTON, RectI { x: action.x + s(18), y: action.y + s(20), w: action.w - s(36), h: s(48) });
    move_window(FORCE_CHECK, RectI { x: action.x + s(18), y: action.y + s(82), w: action.w - s(70), h: s(27) });
    move_window(FORCE_HELP, RectI { x: action.right() - s(44), y: action.y + s(80), w: s(26), h: s(27) });
    move_window(ACTION_STATUS, RectI { x: action.x + s(18), y: action.y + s(122), w: action.w - s(36), h: s(35) });

    move_window(INFO_TITLE, RectI { x: info.x + s(20), y: info.y + s(13), w: s(180), h: s(25) });
    let divider_x = info.x + info.w / 2;
    let left_x = info.x + s(48);
    let left_w = divider_x - left_x - s(24);
    let right_x = divider_x + s(28);
    let right_w = info.right() - right_x - s(24);
    let info_top = info.y + s(45);
    let key_w = s(150);
    let line_h = s(25);

    move_window(TARGET_INFO_TITLE, RectI { x: left_x, y: info_top, w: left_w, h: s(24) });
    move_window(TARGET_STATE, RectI { x: left_x, y: info_top + s(27), w: left_w, h: s(24) });
    move_window(TARGET_VERSION_KEY, RectI { x: left_x, y: info_top + s(58), w: key_w, h: line_h });
    move_window(TARGET_VERSION_VALUE, RectI { x: left_x + key_w, y: info_top + s(58), w: left_w - key_w, h: line_h });
    move_window(TARGET_UPDATE_KEY, RectI { x: left_x, y: info_top + s(83), w: key_w, h: line_h });
    move_window(TARGET_UPDATE_VALUE, RectI { x: left_x + key_w, y: info_top + s(83), w: left_w - key_w, h: line_h });
    move_window(TARGET_STRUCTURE_KEY, RectI { x: left_x, y: info_top + s(108), w: key_w, h: line_h });
    move_window(TARGET_STRUCTURE_VALUE, RectI { x: left_x + key_w, y: info_top + s(108), w: left_w - key_w, h: line_h });

    move_window(PATCH_INFO_TITLE, RectI { x: right_x, y: info_top, w: right_w, h: s(24) });
    move_window(PATCH_STATE, RectI { x: right_x, y: info_top + s(27), w: right_w, h: s(24) });
    move_window(PATCH_NAME_KEY, RectI { x: right_x, y: info_top + s(58), w: key_w, h: line_h });
    move_window(PATCH_NAME_VALUE, RectI { x: right_x + key_w, y: info_top + s(58), w: right_w - key_w, h: line_h });
    move_window(PATCH_DATE_KEY, RectI { x: right_x, y: info_top + s(83), w: key_w, h: line_h });
    move_window(PATCH_DATE_VALUE, RectI { x: right_x + key_w, y: info_top + s(83), w: right_w - key_w, h: line_h });
    move_window(PATCH_SIZE_KEY, RectI { x: right_x, y: info_top + s(108), w: key_w, h: line_h });
    move_window(PATCH_SIZE_VALUE, RectI { x: right_x + key_w, y: info_top + s(108), w: right_w - key_w, h: line_h });

    move_window(LOG_TITLE, RectI { x: log.x + s(22), y: log.y + s(14), w: s(190), h: s(26) });
    move_window(CLEAR_LOG_BUTTON, RectI { x: log.right() - s(144), y: log.y + s(10), w: s(122), h: s(31) });
    move_window(LOG_EDIT, RectI { x: log.x + s(20), y: log.y + s(50), w: log.w - s(40), h: (log.h - s(70)).max(s(110)) });
    InvalidateRect(hwnd, null(), 1);
}

unsafe fn create_controls(hwnd: HWND) {
    TARGET_LABEL = make_static(hwnd, "Директория Jupiter", 0);
    TARGET_HINT = make_static(hwnd, "Выберите каталог, внутри которого находится папка JUPITER", SS_ENDELLIPSIS);
    TARGET_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL, hwnd, ID_TARGET);
    TARGET_BROWSE = make_control_ex(0, "BUTTON", "Обзор…", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_TARGET_BROWSE);
    PATCH_LABEL = make_static(hwnd, "Архив обновления", 0);
    PATCH_HINT = make_static(hwnd, "Выберите ZIP-файл обновления Jupiter", SS_ENDELLIPSIS);
    PATCH_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL, hwnd, ID_PATCH);
    PATCH_BROWSE = make_control_ex(0, "BUTTON", "Обзор…", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_PATCH_BROWSE);
    INSTALL_BUTTON = make_control_ex(0, "BUTTON", "Установить обновление", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW, hwnd, ID_INSTALL);
    FORCE_CHECK = make_control_ex(0, "BUTTON", "Принудительная установка (--force)", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, hwnd, ID_FORCE);
    FORCE_HELP = make_control_ex(0, "BUTTON", "?", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_FORCE_HELP);
    ACTION_STATUS = make_static(hwnd, "Выберите корректную установку Jupiter и ZIP-патч", SS_ENDELLIPSIS);
    INFO_TITLE = make_static(hwnd, "Информация", 0);
    TARGET_INFO_TITLE = make_static(hwnd, "Установка Jupiter", 0);
    TARGET_STATE = make_static(hwnd, "Выберите каталог установки Jupiter", SS_ENDELLIPSIS);
    TARGET_VERSION_KEY = make_static(hwnd, "Domino8.exe", 0);
    TARGET_VERSION_VALUE = make_static(hwnd, "—", SS_ENDELLIPSIS);
    TARGET_UPDATE_KEY = make_static(hwnd, "Последнее обновление", 0);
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
    LOG_TITLE = make_static(hwnd, "Лог выполнения", 0);
    CLEAR_LOG_BUTTON = make_control_ex(0, "BUTTON", "Очистить лог", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON, hwnd, ID_CLEAR_LOG);
    LOG_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "", WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY | WS_VSCROLL, hwnd, 0);
    for h in [TARGET_LABEL, PATCH_LABEL, INFO_TITLE, TARGET_INFO_TITLE, PATCH_INFO_TITLE, LOG_TITLE] {
        apply_font(h, HEADING_FONT);
    }
    apply_font(LOG_EDIT, LOG_FONT);
    EnableWindow(INSTALL_BUTTON, 0);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            CURRENT_DPI = system_dpi();
            GUI_FONT = make_font("Segoe UI", 15, FW_NORMAL);
            HEADING_FONT = make_font("Segoe UI", 16, 600);
            LOG_FONT = make_font("Consolas", 13, FW_NORMAL);
            create_controls(hwnd);
            layout_controls(hwnd);
            refresh_action_state();
            0
        }
        WM_SIZE => {
            if !TARGET_EDIT.is_null() { layout_controls(hwnd); }
            0
        }
        WM_GETMINMAXINFO => {
            let mmi = &mut *(lparam as *mut MINMAXINFO);
            let (mw, mh) = outer_size_for_client(s(840), s(600));
            mmi.ptMinTrackSize.x = mw;
            mmi.ptMinTrackSize.y = mh;
            0
        }
        WM_ERASEBKGND => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let brush = CreateSolidBrush(rgb(248, 250, 252));
            FillRect(hdc, &rc, brush);
            DeleteObject(brush as HGDIOBJ);
            1
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let l = current_layout(hwnd);
            draw_card(hdc, l.action_card, rgb(244, 248, 255), rgb(218, 229, 246), s(14));
            draw_card(hdc, l.info_card, rgb(255, 255, 255), rgb(226, 232, 240), s(14));
            draw_card(hdc, l.log_card, rgb(255, 255, 255), rgb(226, 232, 240), s(14));
            let divider_x = l.info_card.x + l.info_card.w / 2;
            draw_divider(hdc, divider_x, l.info_card.y + s(55), l.info_card.bottom() - s(20));
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM => {
            let dis = &*(lparam as *const DRAWITEMSTRUCT);
            if dis.CtlID as usize == ID_INSTALL {
                let disabled = (dis.itemState & ODS_DISABLED) != 0;
                let pressed = (dis.itemState & ODS_SELECTED) != 0;
                let fill = if disabled { rgb(203, 213, 225) } else if pressed { rgb(29, 78, 216) } else { rgb(37, 99, 235) };
                let border = if disabled { rgb(203, 213, 225) } else { rgb(37, 99, 235) };
                let r = RectI { x: dis.rcItem.left, y: dis.rcItem.top, w: dis.rcItem.right - dis.rcItem.left, h: dis.rcItem.bottom - dis.rcItem.top };
                draw_card(dis.hDC, r, fill, border, s(10));
                SetBkMode(dis.hDC, TRANSPARENT as i32);
                SetTextColor(dis.hDC, rgb(255, 255, 255));
                let old_font = SelectObject(dis.hDC, HEADING_FONT as HGDIOBJ);
                let mut tr = dis.rcItem;
                let caption = text(INSTALL_BUTTON);
                DrawTextW(dis.hDC, w(&caption).as_ptr(), -1, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(dis.hDC, old_font);
                return 1;
            }
            0
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as winapi::shared::windef::HDC;
            let control = lparam as HWND;
            SetBkMode(hdc, TRANSPARENT as i32);
            let color = if control == TARGET_HINT || control == PATCH_HINT
                || control == TARGET_VERSION_KEY || control == TARGET_UPDATE_KEY || control == TARGET_STRUCTURE_KEY
                || control == PATCH_NAME_KEY || control == PATCH_DATE_KEY || control == PATCH_SIZE_KEY {
                rgb(100, 116, 139)
            } else if control == TARGET_STATE {
                match TARGET_STATE_KIND { 1 => rgb(22, 145, 67), 2 => rgb(190, 48, 48), _ => rgb(100, 116, 139) }
            } else if control == PATCH_STATE {
                match PATCH_STATE_KIND { 1 => rgb(22, 145, 67), 2 => rgb(190, 48, 48), _ => rgb(100, 116, 139) }
            } else if control == TARGET_UPDATE_VALUE && !TARGET_LAST_UPDATE_VALID {
                rgb(190, 108, 0)
            } else if control == ACTION_STATUS {
                match ACTION_STATE_KIND {
                    1 => rgb(22, 145, 67), 2 => rgb(37, 99, 235), 3 => rgb(190, 108, 0), _ => rgb(100, 116, 139),
                }
            } else { rgb(15, 23, 42) };
            SetTextColor(hdc, color);
            GetStockObject(NULL_BRUSH as i32) as LRESULT
        }
        WM_COMMAND => {
            let id = (wparam & 0xffff) as usize;
            let notify = ((wparam >> 16) & 0xffff) as UINT;
            match id {
                ID_TARGET_BROWSE => {
                    if let Some(p) = browse_folder(hwnd) {
                        set_text(TARGET_EDIT, &p.to_string_lossy());
                        refresh_target();
                    }
                }
                ID_PATCH_BROWSE => {
                    if let Some(p) = browse_zip(hwnd) {
                        set_text(PATCH_EDIT, &p.to_string_lossy());
                        refresh_patch();
                    }
                }
                ID_TARGET if notify == EN_KILLFOCUS as UINT => refresh_target(),
                ID_PATCH if notify == EN_KILLFOCUS as UINT => refresh_patch(),
                ID_FORCE => refresh_action_state(),
                ID_FORCE_HELP => {
                    MessageBoxW(
                        hwnd,
                        w("--force разрешает продолжить, если LAST_UPDATE отсутствует/некорректен, а также установить патч не новее текущего.\n\nЕсли run.ini или LAST_UPDATE некорректен, JPatch2 не создаёт и не изменяет его после установки.\n\nРезервная копия и её обязательная проверка при --force не отключаются.").as_ptr(),
                        w("Принудительная установка").as_ptr(),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
                ID_CLEAR_LOG => {
                    SetWindowTextW(LOG_EDIT, w("").as_ptr());
                }
                ID_INSTALL => {
                    refresh_target();
                    refresh_patch();
                    if !TARGET_VALID || !PATCH_VALID {
                        MessageBoxW(hwnd, w("Проверьте директорию Jupiter и архив обновления.").as_ptr(), w("JPatch2").as_ptr(), MB_OK | MB_ICONWARNING);
                        return 0;
                    }
                    let target = PathBuf::from(text(TARGET_EDIT).trim());
                    let patch = PathBuf::from(text(PATCH_EDIT).trim());
                    let force = force_checked();
                    SetWindowTextW(LOG_EDIT, w("").as_ptr());
                    set_working_state(true);
                    let hwnd_value = hwnd as usize;
                    thread::spawn(move || {
                        let hwnd = hwnd_value as HWND;
                        let sink_hwnd = hwnd_value;
                        let sink: LogSink = Arc::new(move |line| post_log(sink_hwnd as HWND, line));
                        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
                        let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
                        let logger = Logger::new(exe_dir, Some(sink));
                        if let Some(warn) = logger.init_warning() { logger.warn(warn); }
                        logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
                        logger.info("Режим: GUI");
                        logger.info(format!("Лог: {}", logger.path().display()));
                        let opt = InstallOptions { target, patch, force };
                        let result = updater::run_update(&opt, &logger);
                        let (code, msg) = match result {
                            Ok(()) => (0usize, "Обновление завершено успешно".to_string()),
                            Err(e) => { logger.error(&e); (1usize, e) }
                        };
                        let boxed = Box::new(w(&msg));
                        let ptr = Box::into_raw(boxed);
                        if PostMessageW(hwnd, WM_APP_DONE, code, ptr as LPARAM) == 0 { drop(Box::from_raw(ptr)); }
                    });
                }
                _ => {}
            }
            0
        }
        WM_APP_LOG => {
            if lparam != 0 {
                let b = Box::from_raw(lparam as *mut Vec<u16>);
                append_log(&b);
            }
            0
        }
        WM_APP_DONE => {
            set_working_state(false);
            let b = Box::from_raw(lparam as *mut Vec<u16>);
            let n = b.iter().position(|&x| x == 0).unwrap_or(b.len());
            let message = String::from_utf16_lossy(&b[..n]);
            if wparam == 0 {
                ACTION_STATE_KIND = 1;
                set_text(ACTION_STATUS, "Обновление установлено успешно");
                MessageBoxW(hwnd, w(&message).as_ptr(), w("JPatch2").as_ptr(), MB_OK | MB_ICONINFORMATION);
                refresh_target();
            } else {
                ACTION_STATE_KIND = 3;
                set_text(ACTION_STATUS, "Ошибка обновления — подробности в логе");
                MessageBoxW(hwnd, w(&message).as_ptr(), w("JPatch2 — ошибка").as_ptr(), MB_OK | MB_ICONERROR);
            }
            InvalidateRect(ACTION_STATUS, null(), 1);
            0
        }
        WM_CLOSE => {
            if UPDATING {
                MessageBoxW(hwnd, w("Обновление выполняется. Закрытие JPatch2 до завершения операции недоступно.").as_ptr(), w("JPatch2").as_ptr(), MB_OK | MB_ICONWARNING);
                return 0;
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            if !GUI_FONT.is_null() { DeleteObject(GUI_FONT as HGDIOBJ); }
            if !HEADING_FONT.is_null() { DeleteObject(HEADING_FONT as HGDIOBJ); }
            if !LOG_FONT.is_null() { DeleteObject(LOG_FONT as HGDIOBJ); }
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
        let class = w("JPatch2MainWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc), cbClsExtra: 0, cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, MAKEINTRESOURCEW(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(), lpszClassName: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 { return Err("Не удалось зарегистрировать класс окна".to_string()); }
        let client_w = scale_for_dpi(980, CURRENT_DPI);
        let client_h = scale_for_dpi(680, CURRENT_DPI);
        let (width, height) = outer_size_for_client(client_w, client_h);
        let title = format!("JPatch2 {}", env!("CARGO_PKG_VERSION"));
        let hwnd = CreateWindowExW(
            0, class.as_ptr(), w(&title).as_ptr(), WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT, CW_USEDEFAULT, width, height,
            null_mut(), null_mut(), instance, null_mut(),
        );
        if hwnd.is_null() { return Err("Не удалось создать окно JPatch2".to_string()); }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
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
            let w = scale_for_dpi(980, dpi);
            let h = scale_for_dpi(680, dpi);
            let l = layout_for_size(w, h, dpi);
            assert!(l.top_left.x >= l.margin);
            assert!(l.top_left.right() + l.gap <= l.action_card.x);
            assert!(l.action_card.right() <= l.client_w - l.margin + 1);
            assert!(l.info_card.right() <= l.client_w - l.margin + 1);
            assert!(l.log_card.right() <= l.client_w - l.margin + 1);
            assert!(l.log_card.bottom() <= l.client_h - l.margin + 1);
            assert!(l.top_left.w >= scale_for_dpi(500, dpi));
            assert!(l.log_card.h >= scale_for_dpi(150, dpi));
        }
    }

    #[test]
    fn minimum_layout_does_not_overlap() {
        for dpi in [96u32, 120u32, 144u32] {
            let w = scale_for_dpi(840, dpi);
            let h = scale_for_dpi(600, dpi);
            let l = layout_for_size(w, h, dpi);
            assert!(l.top_left.right() < l.action_card.x);
            assert!(l.info_card.y >= l.top_left.bottom());
            assert!(l.log_card.y >= l.info_card.bottom());
            assert!(l.log_card.bottom() <= l.client_h - l.margin + 1);
        }
    }
}
