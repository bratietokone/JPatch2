use crate::logging::Logger;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::Arc;
use winapi::shared::minwindef::{DWORD, LPVOID};
use winapi::um::fileapi::{GetDriveTypeW, GetLogicalDrives};
use winapi::um::processthreadsapi::{GetCurrentProcessId, ProcessIdToSessionId};
use winapi::um::winbase::{CREATE_NO_WINDOW, DRIVE_FIXED};
use winapi::um::winver::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

#[repr(C)]
struct VsFixedFileInfo {
    dwSignature: DWORD,
    dwStrucVersion: DWORD,
    dwFileVersionMS: DWORD,
    dwFileVersionLS: DWORD,
    dwProductVersionMS: DWORD,
    dwProductVersionLS: DWORD,
    dwFileFlagsMask: DWORD,
    dwFileFlags: DWORD,
    dwFileOS: DWORD,
    dwFileType: DWORD,
    dwFileSubtype: DWORD,
    dwFileDateMS: DWORD,
    dwFileDateLS: DWORD,
}

fn wide(s: &OsStr) -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() }
fn hidden(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn fixed_drive_roots() -> Vec<PathBuf> {
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = Vec::new();
    for i in 0..26u32 {
        if mask & (1u32 << i) == 0 { continue; }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_w = wide(OsStr::new(&root));
        let drive_type = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if drive_type == DRIVE_FIXED {
            roots.push(PathBuf::from(root));
        }
    }
    roots
}

pub fn file_version(path: &Path) -> Result<String, String> {
    let p = wide(path.as_os_str());
    let mut handle: DWORD = 0;
    let size = unsafe { GetFileVersionInfoSizeW(p.as_ptr(), &mut handle) };
    if size == 0 { return Err(format!("Не удалось прочитать File Version: {}", path.display())); }
    let mut data = vec![0u8; size as usize];
    let ok = unsafe { GetFileVersionInfoW(p.as_ptr(), 0, size, data.as_mut_ptr() as LPVOID) };
    if ok == 0 { return Err(format!("GetFileVersionInfoW: {}", path.display())); }

    let root: Vec<u16> = OsStr::new("\\").encode_wide().chain(std::iter::once(0)).collect();
    let mut ptr: LPVOID = null_mut();
    let mut len: u32 = 0;
    let ok = unsafe { VerQueryValueW(data.as_ptr() as *const _, root.as_ptr(), &mut ptr, &mut len) };
    if ok == 0 || ptr.is_null() || len < std::mem::size_of::<VsFixedFileInfo>() as u32 {
        return Err(format!("В {} отсутствует VS_FIXEDFILEINFO", path.display()));
    }
    let v = unsafe { &*(ptr as *const VsFixedFileInfo) };
    Ok(format!("{}.{}.{}.{}",
        v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xffff,
        v.dwFileVersionLS >> 16, v.dwFileVersionLS & 0xffff))
}

pub fn disconnect_other_rdp_sessions(logger: &Arc<Logger>) {
    logger.info("Проверка RDP-сессий");
    let mut current_session: DWORD = 0;
    let got = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut current_session) } != 0;
    if got { logger.info(format!("Текущая сессия: {}", current_session)); }

    let output = hidden("cmd.exe").args(["/C", "query user"]).output();
    let output = match output {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            logger.warn(format!("query user завершился с кодом {:?}; отключение RDP-сессий пропущено", o.status.code()));
            return;
        }
        Err(e) => {
            logger.warn(format!("Не удалось выполнить query user: {}", e));
            return;
        }
    };

    let mut ids = Vec::<u32>::new();
    for line in output.stdout.split(|b| *b == b'\n' || *b == b'\r') {
        if line.is_empty() { continue; }
        for token in line.split(|b| b.is_ascii_whitespace()).filter(|t| !t.is_empty()) {
            if token.iter().all(|b| b.is_ascii_digit()) {
                if let Ok(s) = std::str::from_utf8(token) {
                    if let Ok(id) = s.parse::<u32>() {
                        ids.push(id);
                        break;
                    }
                }
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();

    for id in ids {
        if got && id == current_session { continue; }
        logger.info(format!("Завершение RDP-сессии {}", id));
        match hidden("logoff.exe").arg(id.to_string()).output() {
            Ok(o) if o.status.success() => logger.info(format!("RDP-сессия {} завершена", id)),
            Ok(o) => logger.warn(format!("Не удалось завершить RDP-сессию {} (код {:?})", id, o.status.code())),
            Err(e) => logger.warn(format!("Ошибка logoff для сессии {}: {}", id, e)),
        }
    }
}

pub fn stop_jupiter_processes(logger: &Arc<Logger>) -> Result<(), String> {
    const PROCESSES: &[(&str, bool)] = &[
        ("Domino8", false),
        ("run", false),
        ("chp", true),
        ("SWPlayer", false),
        ("showfastreport", false),
    ];

    logger.info("Остановка процессов Jupiter");
    for (name, kill_tree) in PROCESSES {
        let image = format!("{}.exe", name);
        let mut command = hidden("taskkill.exe");
        command.arg("/F");
        if *kill_tree {
            command.arg("/T");
            logger.info(format!("Остановка {} и всех дочерних процессов", image));
        }
        let output = command.args(["/IM", &image]).output();
        match output {
            Ok(o) if o.status.success() => {
                if *kill_tree {
                    logger.info(format!("{} и дерево дочерних процессов остановлены", image));
                } else {
                    logger.info(format!("{} остановлен", image));
                }
            }
            Ok(_) => logger.info(format!("{} не запущен или уже остановлен", image)),
            Err(e) => logger.warn(format!("Не удалось выполнить taskkill для {}: {}", image, e)),
        }

        let filter = format!("IMAGENAME eq {}", image);
        let check = hidden("tasklist.exe").args(["/FI", &filter, "/FO", "CSV", "/NH"]).output()
            .map_err(|e| format!("Не удалось проверить процесс {}: {}", image, e))?;
        let txt = String::from_utf8_lossy(&check.stdout).to_ascii_lowercase();
        let needle = format!("\"{}\"", image.to_ascii_lowercase());
        if txt.contains(&needle) {
            return Err(format!("Не удалось остановить процесс {}", image));
        }
    }
    Ok(())
}
