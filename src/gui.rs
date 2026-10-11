use crate::logging::{LogSink, Logger};
use crate::updater::{self, InstallOptions};
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;
use winapi::ctypes::c_void;
use winapi::shared::minwindef::{DWORD, HINSTANCE, LPARAM, LRESULT, UINT, WPARAM};
use winapi::shared::windef::{HBRUSH, HFONT, HMENU, HWND};
use winapi::um::commdlg::{GetOpenFileNameW, OPENFILENAMEW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST};
use winapi::um::libloaderapi::GetModuleHandleW;
use winapi::um::wingdi::{
    CreateFontW, GetStockObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_GUI_FONT, DEFAULT_PITCH, FF_DONTCARE, FW_NORMAL, OUT_DEFAULT_PRECIS,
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
const WM_APP_LOG: UINT = WM_APP + 1;
const WM_APP_DONE: UINT = WM_APP + 2;

static mut TARGET_EDIT: HWND = null_mut();
static mut PATCH_EDIT: HWND = null_mut();
static mut FORCE_CHECK: HWND = null_mut();
static mut INSTALL_BUTTON: HWND = null_mut();
static mut STATUS_LABEL: HWND = null_mut();
static mut LOG_EDIT: HWND = null_mut();
static mut GUI_FONT: HFONT = null_mut();
static mut LOG_FONT: HFONT = null_mut();

fn w(s: &str) -> Vec<u16> { OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() }

fn text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        let mut b = vec![0u16; n as usize + 1];
        GetWindowTextW(hwnd, b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..n as usize])
    }
}

fn set_text(hwnd: HWND, s: &str) { unsafe { SetWindowTextW(hwnd, w(s).as_ptr()); } }
fn set_font(hwnd: HWND) { unsafe { SendMessageW(hwnd, WM_SETFONT, GUI_FONT as WPARAM, 1); } }

unsafe fn make_font(face: &str, height: i32) -> HFONT {
    let f = CreateFontW(
        -height, 0, 0, 0, FW_NORMAL,
        0, 0, 0,
        DEFAULT_CHARSET as DWORD,
        OUT_DEFAULT_PRECIS as DWORD,
        CLIP_DEFAULT_PRECIS as DWORD,
        CLEARTYPE_QUALITY as DWORD,
        (DEFAULT_PITCH | FF_DONTCARE) as DWORD,
        w(face).as_ptr(),
    );
    if f.is_null() { GetStockObject(DEFAULT_GUI_FONT as i32) as HFONT } else { f }
}

unsafe fn make_control_ex(ex_style: DWORD, class: &str, value: &str, style: DWORD,
    x: i32, y: i32, width: i32, height: i32, parent: HWND, id: usize) -> HWND {
    let h = CreateWindowExW(ex_style, w(class).as_ptr(), w(value).as_ptr(), style,
        x, y, width, height, parent, id as HMENU, GetModuleHandleW(null()), null_mut());
    set_font(h);
    h
}

unsafe fn make_control(class: &str, value: &str, style: DWORD,
    x: i32, y: i32, width: i32, height: i32, parent: HWND, id: usize) -> HWND {
    make_control_ex(0, class, value, style, x, y, width, height, parent, id)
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
            let n = buffer.iter().position(|&x| x == 0).unwrap_or(0);
            Some(PathBuf::from(String::from_utf16_lossy(&buffer[..n])))
        } else { None }
    }
}

fn browse_folder(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let title = w("Выберите каталог установки (внутри должна находиться папка JUPITER)");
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

fn post_log(hwnd: HWND, line: String) {
    let mut s = line;
    s.push_str("\r\n");
    let boxed = Box::new(w(&s));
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

unsafe extern "system" fn wndproc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            GUI_FONT = make_font("Segoe UI", 16);
            LOG_FONT = make_font("Consolas", 15);

            make_control("STATIC", "Директория Jupiter", WS_CHILD | WS_VISIBLE | SS_NOPREFIX, 20, 18, 145, 22, hwnd, 0);
            make_control("STATIC", "Выберите каталог, внутри которого находится папка JUPITER", WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
                168, 18, 520, 22, hwnd, 0);
            TARGET_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                20, 43, 625, 27, hwnd, ID_TARGET);
            make_control("BUTTON", "Обзор...", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                655, 42, 92, 29, hwnd, ID_TARGET_BROWSE);
            STATUS_LABEL = make_control("STATIC", "Jupiter не выбран", WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
                20, 78, 727, 24, hwnd, 0);

            make_control("STATIC", "Архив обновления", WS_CHILD | WS_VISIBLE | SS_NOPREFIX, 20, 118, 180, 22, hwnd, 0);
            PATCH_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "", WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                20, 143, 625, 27, hwnd, ID_PATCH);
            make_control("BUTTON", "Обзор...", WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON,
                655, 142, 92, 29, hwnd, ID_PATCH_BROWSE);

            FORCE_CHECK = make_control("BUTTON", "Принудительная установка (--force)",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX, 20, 190, 330, 28, hwnd, ID_FORCE);
            INSTALL_BUTTON = make_control("BUTTON", "Установить обновление",
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON, 535, 184, 212, 36, hwnd, ID_INSTALL);

            make_control("STATIC", "", WS_CHILD | WS_VISIBLE | SS_ETCHEDHORZ, 20, 235, 727, 2, hwnd, 0);
            make_control("STATIC", "Лог выполнения", WS_CHILD | WS_VISIBLE | SS_NOPREFIX, 20, 250, 160, 22, hwnd, 0);
            LOG_EDIT = make_control_ex(WS_EX_CLIENTEDGE, "EDIT", "",
                WS_CHILD | WS_VISIBLE | ES_MULTILINE | ES_AUTOVSCROLL | ES_READONLY | WS_VSCROLL,
                20, 275, 727, 300, hwnd, 0);
            SendMessageW(LOG_EDIT, WM_SETFONT, LOG_FONT as WPARAM, 1);
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xffff;
            match id {
                ID_TARGET_BROWSE => {
                    if let Some(p) = browse_folder(hwnd) {
                        set_text(TARGET_EDIT, &p.to_string_lossy());
                        match updater::inspect_target(&p) {
                            Ok(s) => set_text(STATUS_LABEL, &s),
                            Err(e) => set_text(STATUS_LABEL, &format!("Не найден Jupiter: {}", e)),
                        }
                    }
                }
                ID_PATCH_BROWSE => {
                    if let Some(p) = browse_zip(hwnd) { set_text(PATCH_EDIT, &p.to_string_lossy()); }
                }
                ID_INSTALL => {
                    let target = text(TARGET_EDIT);
                    let patch = text(PATCH_EDIT);
                    if target.trim().is_empty() || patch.trim().is_empty() {
                        MessageBoxW(hwnd, w("Выберите директорию Jupiter и архив обновления.").as_ptr(), w("JPatch2").as_ptr(), MB_OK | MB_ICONWARNING);
                        return 0;
                    }
                    let target_path = PathBuf::from(&target);
                    match updater::inspect_target(&target_path) {
                        Ok(s) => set_text(STATUS_LABEL, &s),
                        Err(e) => {
                            MessageBoxW(hwnd, w(&e).as_ptr(), w("JPatch2 - директория Jupiter").as_ptr(), MB_OK | MB_ICONWARNING);
                            set_text(STATUS_LABEL, "Jupiter не найден");
                            return 0;
                        }
                    }

                    let force = SendMessageW(FORCE_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
                    EnableWindow(INSTALL_BUTTON, 0);
                    EnableWindow(TARGET_EDIT, 0);
                    EnableWindow(PATCH_EDIT, 0);
                    EnableWindow(FORCE_CHECK, 0);
                    SetWindowTextW(LOG_EDIT, w("").as_ptr());
                    set_text(STATUS_LABEL, "Выполняется обновление...");
                    let hwnd_value = hwnd as usize;
                    let target = target_path;
                    let patch = PathBuf::from(patch);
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
            EnableWindow(INSTALL_BUTTON, 1);
            EnableWindow(TARGET_EDIT, 1);
            EnableWindow(PATCH_EDIT, 1);
            EnableWindow(FORCE_CHECK, 1);
            let b = Box::from_raw(lparam as *mut Vec<u16>);
            let n = b.iter().position(|&x| x == 0).unwrap_or(b.len());
            let msg = String::from_utf16_lossy(&b[..n]);
            if wparam == 0 {
                set_text(STATUS_LABEL, "Готово — обновление установлено успешно");
                MessageBoxW(hwnd, w(&msg).as_ptr(), w("JPatch2").as_ptr(), MB_OK | MB_ICONINFORMATION);
            } else {
                set_text(STATUS_LABEL, "Ошибка обновления — подробности в логе");
                MessageBoxW(hwnd, w(&msg).as_ptr(), w("JPatch2 - ошибка").as_ptr(), MB_OK | MB_ICONERROR);
            }
            0
        }
        WM_DESTROY => { PostQuitMessage(0); 0 }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() -> Result<(), String> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(null());
        let class = w("JPatch2MainWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc), cbClsExtra: 0, cbWndExtra: 0,
            hInstance: instance,
            hIcon: LoadIconW(instance, MAKEINTRESOURCEW(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
            lpszMenuName: null(), lpszClassName: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 { return Err("Не удалось зарегистрировать класс окна".to_string()); }
        let title = format!("JPatch2 {}", env!("CARGO_PKG_VERSION"));
        let hwnd = CreateWindowExW(0, class.as_ptr(), w(&title).as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT, CW_USEDEFAULT, 785, 635, null_mut(), null_mut(), instance, null_mut());
        if hwnd.is_null() { return Err("Не удалось создать окно JPatch2".to_string()); }
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}
