from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

WINDOWS_UTIL = r'''use crate::logging::Logger;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use winapi::shared::minwindef::{DWORD, FALSE, LPVOID};
use winapi::um::fileapi::{GetDriveTypeW, GetLogicalDrives};
use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
use winapi::um::processthreadsapi::{
    GetCurrentProcessId, OpenProcess, ProcessIdToSessionId, TerminateProcess,
};
use winapi::um::tlhelp32::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use winapi::um::winbase::{
    QueryFullProcessImageNameW, CREATE_NO_WINDOW, DRIVE_FIXED,
};
use winapi::um::winnt::{PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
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

#[derive(Clone, Debug)]
struct ProcessInfo {
    pid: u32,
    parent_pid: u32,
    name: String,
    path: Option<PathBuf>,
    session_id: Option<u32>,
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn hidden(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn fixed_drive_roots() -> Vec<PathBuf> {
    let mask = unsafe { GetLogicalDrives() };
    let mut roots = Vec::new();
    for i in 0..26u32 {
        if mask & (1u32 << i) == 0 {
            continue;
        }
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
    if size == 0 {
        return Err(format!("Не удалось прочитать File Version: {}", path.display()));
    }
    let mut data = vec![0u8; size as usize];
    let ok = unsafe { GetFileVersionInfoW(p.as_ptr(), 0, size, data.as_mut_ptr() as LPVOID) };
    if ok == 0 {
        return Err(format!("GetFileVersionInfoW: {}", path.display()));
    }

    let root: Vec<u16> = OsStr::new("\\")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut ptr: LPVOID = null_mut();
    let mut len: u32 = 0;
    let ok = unsafe {
        VerQueryValueW(
            data.as_ptr() as *const _,
            root.as_ptr(),
            &mut ptr,
            &mut len,
        )
    };
    if ok == 0 || ptr.is_null() || len < std::mem::size_of::<VsFixedFileInfo>() as u32 {
        return Err(format!("В {} отсутствует VS_FIXEDFILEINFO", path.display()));
    }
    let v = unsafe { &*(ptr as *const VsFixedFileInfo) };
    Ok(format!(
        "{}.{}.{}.{}",
        v.dwFileVersionMS >> 16,
        v.dwFileVersionMS & 0xffff,
        v.dwFileVersionLS >> 16,
        v.dwFileVersionLS & 0xffff
    ))
}

fn utf16_z(value: &[u16]) -> String {
    let len = value.iter().position(|&v| v == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..len])
}

fn process_path(pid: u32) -> Option<PathBuf> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
    if handle.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as DWORD;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(handle) };
    if ok == 0 || len == 0 {
        None
    } else {
        Some(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len as usize],
        )))
    }
}

fn process_session_id(pid: u32) -> Option<u32> {
    let mut session: DWORD = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut session) } != 0 {
        Some(session)
    } else {
        None
    }
}

fn enumerate_processes() -> Result<Vec<ProcessInfo>, String> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err("Не удалось получить список процессов Windows".to_string());
    }

    let mut result = Vec::new();
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    while ok != FALSE {
        let pid = entry.th32ProcessID;
        if pid != 0 {
            result.push(ProcessInfo {
                pid,
                parent_pid: entry.th32ParentProcessID,
                name: utf16_z(&entry.szExeFile),
                path: process_path(pid),
                session_id: process_session_id(pid),
            });
        }
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    unsafe { CloseHandle(snapshot) };
    Ok(result)
}

fn normalize_path(path: &Path) -> String {
    let mut value = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = value.strip_prefix("\\\\?\\UNC\\") {
        value = format!("\\\\{}", rest);
    } else if let Some(rest) = value.strip_prefix("\\\\?\\") {
        value = rest.to_string();
    }
    while value.len() > 3 && value.ends_with('\\') {
        value.pop();
    }
    value.to_lowercase()
}

fn path_is_inside(path: &Path, root: &Path) -> bool {
    let path = normalize_path(path);
    let root = normalize_path(root);
    if path == root {
        return true;
    }
    let prefix = format!("{}\\", root);
    path.starts_with(&prefix)
}

fn is_chp(process: &ProcessInfo) -> bool {
    process.name.eq_ignore_ascii_case("chp.exe")
}

fn is_known_jupiter_name(name: &str) -> bool {
    [
        "domino8.exe",
        "run.exe",
        "chp.exe",
        "swplayer.exe",
        "showfastreport.exe",
    ]
    .iter()
    .any(|candidate| name.eq_ignore_ascii_case(candidate))
}

fn direct_target_pids(processes: &[ProcessInfo], target: &Path) -> HashSet<u32> {
    let current_pid = unsafe { GetCurrentProcessId() };
    processes
        .iter()
        .filter(|process| process.pid != current_pid)
        .filter(|process| {
            process
                .path
                .as_deref()
                .map(|path| path_is_inside(path, target))
                .unwrap_or(false)
        })
        .map(|process| process.pid)
        .collect()
}

fn related_chp_pids(processes: &[ProcessInfo], direct: &HashSet<u32>) -> HashSet<u32> {
    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut result = HashSet::new();

    for pid in direct {
        let Some(process) = by_pid.get(pid) else {
            continue;
        };
        if is_chp(process) {
            result.insert(process.pid);
        }

        let mut parent_pid = process.parent_pid;
        let mut visited = HashSet::new();
        for _ in 0..32 {
            if parent_pid == 0 || !visited.insert(parent_pid) {
                break;
            }
            let Some(parent) = by_pid.get(&parent_pid) else {
                break;
            };
            if is_chp(parent) {
                result.insert(parent.pid);
            }
            parent_pid = parent.parent_pid;
        }
    }
    result
}

fn process_label(process: &ProcessInfo) -> String {
    let path = process
        .path
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| process.name.clone());
    let session = process
        .session_id
        .map(|v| v.to_string())
        .unwrap_or_else(|| "?".to_string());
    format!("PID {} | Session {} | {}", process.pid, session, path)
}

fn terminate_pid(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE, FALSE, pid) };
    if handle.is_null() {
        return false;
    }
    let ok = unsafe { TerminateProcess(handle, 1) } != 0;
    unsafe { CloseHandle(handle) };
    ok
}

fn terminate_chp_tree(process: &ProcessInfo, logger: &Arc<Logger>, guard: bool) {
    let prefix = if guard { "Guard: " } else { "" };
    logger.info(format!(
        "{}остановка chp.exe и его дерева: {}",
        prefix,
        process_label(process)
    ));
    match hidden("taskkill.exe")
        .args(["/F", "/T", "/PID", &process.pid.to_string()])
        .output()
    {
        Ok(output) if output.status.success() => logger.info(format!(
            "{}дерево chp.exe остановлено: PID {}",
            prefix, process.pid
        )),
        Ok(_) => logger.info(format!(
            "{}chp.exe PID {} уже завершён или недоступен",
            prefix, process.pid
        )),
        Err(error) => logger.warn(format!(
            "{}не удалось выполнить taskkill для chp.exe PID {}: {}",
            prefix, process.pid, error
        )),
    }
}

fn terminate_matching_once(
    target: &Path,
    logger: &Arc<Logger>,
    guard: bool,
) -> Result<usize, String> {
    let processes = enumerate_processes()?;
    let direct = direct_target_pids(&processes, target);
    if direct.is_empty() {
        return Ok(0);
    }

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let chp_pids = related_chp_pids(&processes, &direct);

    let mut chp_sorted: Vec<u32> = chp_pids.iter().copied().collect();
    chp_sorted.sort_unstable();
    for pid in &chp_sorted {
        if let Some(process) = by_pid.get(pid) {
            terminate_chp_tree(process, logger, guard);
        }
    }

    let prefix = if guard { "Guard: " } else { "" };
    let mut direct_sorted: Vec<u32> = direct.iter().copied().collect();
    direct_sorted.sort_unstable();
    for pid in direct_sorted {
        if chp_pids.contains(&pid) {
            continue;
        }
        if let Some(process) = by_pid.get(&pid) {
            if terminate_pid(pid) {
                logger.info(format!(
                    "{}остановлен процесс текущего Jupiter: {}",
                    prefix,
                    process_label(process)
                ));
            }
        }
    }

    Ok(direct.len())
}

fn remaining_target_processes(target: &Path) -> Result<Vec<ProcessInfo>, String> {
    let processes = enumerate_processes()?;
    let direct = direct_target_pids(&processes, target);
    Ok(processes
        .into_iter()
        .filter(|process| direct.contains(&process.pid))
        .collect())
}

pub fn stop_jupiter_processes_for_target(
    target: &Path,
    logger: &Arc<Logger>,
) -> Result<(), String> {
    logger.info(format!(
        "Остановка процессов только для текущей установки Jupiter: {}",
        target.display()
    ));
    logger.info("RDP/RemoteApp-сессии не завершаются");

    let first_snapshot = enumerate_processes()?;
    for process in &first_snapshot {
        if process.path.is_none() && is_known_jupiter_name(&process.name) {
            logger.warn(format!(
                "Не удалось определить путь процесса {} PID {} (Session {:?}); по одному имени процесс завершаться не будет",
                process.name, process.pid, process.session_id
            ));
        }
    }

    for attempt in 1..=3 {
        let found = terminate_matching_once(target, logger, false)?;
        thread::sleep(Duration::from_millis(250));
        let remaining = remaining_target_processes(target)?;
        if remaining.is_empty() {
            if found == 0 && attempt == 1 {
                logger.info("Процессы текущей установки Jupiter не запущены");
            } else {
                logger.info("Процессы текущей установки Jupiter остановлены");
            }
            return Ok(());
        }
        if attempt < 3 {
            logger.warn(format!(
                "После попытки {} остались процессы текущего Jupiter: {}. Повторная остановка",
                attempt,
                remaining.len()
            ));
        }
    }

    let remaining = remaining_target_processes(target)?;
    let details = remaining
        .iter()
        .map(process_label)
        .collect::<Vec<_>>()
        .join("; ");
    Err(format!(
        "Не удалось остановить процессы обновляемой установки Jupiter: {}",
        details
    ))
}

pub struct ProcessGuard {
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
    logger: Arc<Logger>,
}

impl ProcessGuard {
    pub fn start(target: &Path, logger: &Arc<Logger>) -> Result<Self, String> {
        let _ = enumerate_processes()?;
        logger.info(format!(
            "Включена защита от повторного запуска процессов из {} на время установки патча",
            target.display()
        ));

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let target = target.to_path_buf();
        let thread_logger = Arc::clone(logger);
        let handle = thread::spawn(move || {
            let mut warned = false;
            while !stop_thread.load(Ordering::Acquire) {
                match terminate_matching_once(&target, &thread_logger, true) {
                    Ok(_) => warned = false,
                    Err(error) => {
                        if !warned {
                            thread_logger.warn(format!(
                                "Guard не смог проверить процессы: {}",
                                error
                            ));
                            warned = true;
                        }
                    }
                }
                for _ in 0..5 {
                    if stop_thread.load(Ordering::Acquire) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        });

        Ok(Self {
            stop,
            handle: Some(handle),
            logger: Arc::clone(logger),
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        self.logger
            .info("Защита от повторного запуска процессов отключена");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_matching_is_case_insensitive_and_scoped() {
        let root = Path::new(r"C:\JP1\JUPITER");
        assert!(path_is_inside(
            Path::new(r"c:\jp1\jupiter\BIN\Domino8.exe"),
            root
        ));
        assert!(path_is_inside(Path::new(r"C:\JP1\JUPITER"), root));
        assert!(!path_is_inside(
            Path::new(r"C:\JP10\JUPITER\BIN\Domino8.exe"),
            root
        ));
        assert!(!path_is_inside(
            Path::new(r"C:\JP2\JUPITER\BIN\Domino8.exe"),
            root
        ));
    }

    #[test]
    fn chp_ancestor_is_associated_with_target_child() {
        let processes = vec![
            ProcessInfo {
                pid: 100,
                parent_pid: 1,
                name: "chp.exe".into(),
                path: Some(PathBuf::from(r"C:\JP2\chp.exe")),
                session_id: Some(7),
            },
            ProcessInfo {
                pid: 101,
                parent_pid: 100,
                name: "cmd.exe".into(),
                path: Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
                session_id: Some(7),
            },
            ProcessInfo {
                pid: 102,
                parent_pid: 101,
                name: "domino8.exe".into(),
                path: Some(PathBuf::from(r"C:\JP1\JUPITER\BIN\domino8.exe")),
                session_id: Some(7),
            },
        ];
        let direct = direct_target_pids(&processes, Path::new(r"C:\JP1\JUPITER"));
        assert!(direct.contains(&102));
        let chp = related_chp_pids(&processes, &direct);
        assert!(chp.contains(&100));
    }
}
'''


def replace_once(text: str, old: str, new: str, label: str) -> str:
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:120]!r}")
    return text.replace(old, new, 1)


# Replace process-management implementation.
(ROOT / "src" / "windows_util.rs").write_text(WINDOWS_UTIL, encoding="utf-8")

# Reorder update flow: backup -> targeted stop -> guard -> access/install.
updater_path = ROOT / "src" / "updater.rs"
updater = updater_path.read_text(encoding="utf-8")
old = '''    windows_util::disconnect_other_rdp_sessions(logger);\n    windows_util::stop_jupiter_processes(logger)?;\n    zip_util::check_rw_access(&target, logger)?;\n\n    zip_util::extract_patch(patch, &target, logger)?;\n\n    if can_write_last_update {\n        logger.info("Обновление LAST_UPDATE");\n        ini::write_last_update(&run_ini, patch_dt)?;\n        match ini::read_last_update(&run_ini) {\n            LastUpdate::Valid(v) if v == patch_dt => {\n                logger.info(format!("LAST_UPDATE = {}", v.format("%d/%m/%Y %H:%M:%S")))\n            }\n            _ => return Err("Не удалось подтвердить новое значение LAST_UPDATE".to_string()),\n        }\n    } else {\n        logger.warn("LAST_UPDATE не изменялся (--force при отсутствующем/некорректном run.ini)");\n    }\n'''
new = '''    windows_util::stop_jupiter_processes_for_target(&target, logger)?;\n    let process_guard = windows_util::ProcessGuard::start(&target, logger)?;\n\n    let install_result = (|| -> Result<(), String> {\n        zip_util::check_rw_access(&target, logger)?;\n        zip_util::extract_patch(patch, &target, logger)?;\n\n        if can_write_last_update {\n            logger.info("Обновление LAST_UPDATE");\n            ini::write_last_update(&run_ini, patch_dt)?;\n            match ini::read_last_update(&run_ini) {\n                LastUpdate::Valid(v) if v == patch_dt => {\n                    logger.info(format!("LAST_UPDATE = {}", v.format("%d/%m/%Y %H:%M:%S")))\n                }\n                _ => return Err("Не удалось подтвердить новое значение LAST_UPDATE".to_string()),\n            }\n        } else {\n            logger.warn("LAST_UPDATE не изменялся (--force при отсутствующем/некорректном run.ini)");\n        }\n        Ok(())\n    })();\n\n    process_guard.stop();\n    install_result?;\n'''
updater = replace_once(updater, old, new, "updater process flow")
updater = updater.replace(
    'logger.info("Режим только backup: процессы Jupiter и RDP-сессии не останавливаются");',
    'logger.info("Режим только backup: процессы Jupiter не останавливаются; RDP/RemoteApp-сессии не затрагиваются");',
)
updater_path.write_text(updater, encoding="utf-8")

# Version + WinAPI feature.
cargo_path = ROOT / "Cargo.toml"
cargo = cargo_path.read_text(encoding="utf-8")
cargo = replace_once(cargo, 'version = "2.3.2"', 'version = "2.4.0"', "Cargo version")
cargo = replace_once(cargo, '"processthreadsapi", "processenv", "shlobj", "synchapi", "winbase",', '"processthreadsapi", "processenv", "shlobj", "synchapi", "tlhelp32", "winbase",', "tlhelp32 feature")
cargo_path.write_text(cargo, encoding="utf-8")

build_path = ROOT / "build.rs"
build = build_path.read_text(encoding="utf-8")
if "2.3.2.0" not in build:
    raise RuntimeError("2.3.2.0 not found in build.rs")
build = build.replace("2.3.2.0", "2.4.0.0")
build_path.write_text(build, encoding="utf-8")

# More generous visual padding for the two mode tabs.
gui_path = ROOT / "src" / "gui_v4.rs"
gui = gui_path.read_text(encoding="utf-8")
gui = replace_once(gui, "    let tab_y = sc(14);\n    let content_y = sc(58);", "    let tab_y = sc(10);\n    let content_y = sc(68);", "tab vertical spacing")
gui = replace_once(
    gui,
    "    move_window(TAB_SINGLE_BUTTON, RectI { x: layout.margin, y: layout.tab_y, w: s(170), h: s(34) });\n    move_window(TAB_BATCH_BUTTON, RectI { x: layout.margin + s(180), y: layout.tab_y, w: s(190), h: s(34) });",
    "    move_window(TAB_SINGLE_BUTTON, RectI { x: layout.margin, y: layout.tab_y, w: s(192), h: s(44) });\n    move_window(TAB_BATCH_BUTTON, RectI { x: layout.margin + s(204), y: layout.tab_y, w: s(224), h: s(44) });",
    "tab button size",
)
gui_path.write_text(gui, encoding="utf-8")

# README updates.
readme_path = ROOT / "README.md"
readme = readme_path.read_text(encoding="utf-8")
readme = replace_once(readme, "Текущая версия: **2.3.2**.", "Текущая версия: **2.4.0**.", "README version")
old_bullet = "- Перед обычным обновлением завершаются процессы Jupiter и отключаются остальные RDP-сессии; в режиме «Только бэкап» процессы и RDP-сессии не трогаются."
new_bullet = "- Перед обычным обновлением завершаются только процессы, относящиеся к обновляемой папке `JUPITER`; RDP/RemoteApp-сессии целиком не завершаются."
readme = replace_once(readme, old_bullet, new_bullet, "README process bullet")
anchor = "## Режим «Только бэкап»\n"
process_section = '''## Процессы и RemoteApp\n\nПосле успешного создания и проверки backup JPatch2 останавливает процессы **только текущей установки**. Принадлежность определяется по полному пути EXE внутри обновляемой папки `JUPITER`; совпадения одного имени процесса недостаточно.\n\nДля `chp.exe` действует специальное правило: если сам `chp.exe` находится в текущем `JUPITER` **или является предком процесса, запущенного из текущего `JUPITER`**, JPatch2 завершает конкретный `chp.exe` по PID вместе с его деревом дочерних процессов. Это покрывает сценарии, когда `chp.exe` расположен в другой папке, но запускает `domino8.exe`/скрипт текущей установки.\n\nRDP/RemoteApp-сессии не завершаются через `logoff`. `Session ID` используется только для диагностики в логе. Поэтому при последовательном массовом обновлении процессы соседних установок Jupiter и другие RemoteApp-приложения пользователей продолжают работать.\n\nНа время распаковки патча включается process guard с проверкой примерно каждые 250 мс. Если пользователь или планировщик повторно запускает процесс из обновляемой папки, JPatch2 завершает его; если обнаруживается связанный `chp.exe`, завершается его дерево. Guard отключается после окончания установки и обновления `LAST_UPDATE`.\n\n'''
if process_section not in readme:
    readme = replace_once(readme, anchor, process_section + anchor, "README process section")
readme_path.write_text(readme, encoding="utf-8")

# Changelog entry.
changelog_path = ROOT / "CHANGELOG.md"
changelog = changelog_path.read_text(encoding="utf-8")
entry = '''## 2.4.0 — 2026-10-13\n\n### Процессы и RemoteApp\n\n- Удалено глобальное завершение RDP-сессий через `query user` / `logoff`; RemoteApp-сессии пользователей остаются активными.\n- Перед установкой патча JPatch2 завершает только процессы, чей полный путь относится к текущей папке `JUPITER`. Процессы соседних установок не затрагиваются.\n- Остановка выполняется по конкретным PID, а не по одному имени процесса.\n- Для `chp.exe` учитывается как путь самого `chp.exe`, так и фактическое дерево запущенных им процессов: если потомок запущен из обновляемого `JUPITER`, соответствующий `chp.exe` завершается вместе со своим деревом.\n- Добавлена повторная проверка остановки процессов с несколькими попытками.\n- На критический период установки включается guard: примерно каждые 250 мс он завершает новые процессы из обновляемого `JUPITER` и связанные с ними деревья `chp.exe`.\n- `Session ID` сохраняется в диагностических сообщениях лога, но не используется для завершения всей RDP-сессии.\n- Логика одинакова для разового и последовательного массового обновления.\n\n### Интерфейс\n\n- Кнопки вкладок **«Разовое обновление»** и **«Массовое обновление»** увеличены по ширине и высоте; внутренний визуальный отступ вокруг текста стал заметно больше.\n\n'''
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
if "## 2.4.0" not in changelog:
    changelog = replace_once(changelog, marker, marker + entry, "CHANGELOG 2.4.0")
changelog_path.write_text(changelog, encoding="utf-8")

print("JPatch2 2.4.0 patch applied")
