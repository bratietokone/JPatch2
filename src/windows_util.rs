// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use crate::logging::Logger;
use crate::services;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use winapi::shared::minwindef::{DWORD, FALSE, LPVOID};
use winapi::um::fileapi::{GetDriveTypeW, GetLogicalDrives};
use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
use winapi::um::processthreadsapi::{
    GetCurrentProcessId, OpenProcess, ProcessIdToSessionId, TerminateProcess,
};
use winapi::um::tlhelp32::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use winapi::um::winbase::{QueryFullProcessImageNameW, CREATE_NO_WINDOW, DRIVE_FIXED};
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
        return Err(format!(
            "Не удалось прочитать File Version: {}",
            path.display()
        ));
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
    let ok =
        unsafe { VerQueryValueW(data.as_ptr() as *const _, root.as_ptr(), &mut ptr, &mut len) };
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

pub(crate) fn process_path(pid: u32) -> Option<PathBuf> {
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

pub(crate) fn path_is_inside(path: &Path, root: &Path) -> bool {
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

fn restart_manager_pids(details: &str) -> HashSet<u32> {
    let mut result = HashSet::new();
    let mut rest = details;
    while let Some(index) = rest.find("PID ") {
        let tail = &rest[index + 4..];
        let digit_count = tail
            .as_bytes()
            .iter()
            .take_while(|value| value.is_ascii_digit())
            .count();
        if digit_count == 0 {
            rest = tail;
            continue;
        }
        if let Ok(pid) = tail[..digit_count].parse::<u32>() {
            result.insert(pid);
        }
        rest = &tail[digit_count..];
    }
    result
}

fn confirmed_known_blocker_pids(
    processes: &[ProcessInfo],
    blocking_pids: &HashSet<u32>,
    current_pid: u32,
) -> Vec<u32> {
    let mut result = processes
        .iter()
        .filter(|process| process.pid != current_pid)
        .filter(|process| blocking_pids.contains(&process.pid))
        .filter(|process| is_known_jupiter_name(&process.name))
        .map(|process| process.pid)
        .collect::<Vec<_>>();
    result.sort_unstable();
    result.dedup();
    result
}

pub fn force_kill_locking_jupiter_processes(
    path: &Path,
    logger: &Arc<Logger>,
) -> Result<usize, String> {
    let Some(details) = locking_processes_text(path) else {
        logger.warn(format!(
            "Restart Manager не вернул блокирующие процессы для {}",
            path.display()
        ));
        return Ok(0);
    };

    let blocking_pids = restart_manager_pids(&details);
    if blocking_pids.is_empty() {
        logger.warn(format!(
            "Restart Manager не вернул PID блокировщиков для {}",
            path.display()
        ));
        return Ok(0);
    }

    let processes = enumerate_processes()?;
    let current_pid = unsafe { GetCurrentProcessId() };
    let protected = services::service_pids()?;
    let confirmed = confirmed_known_blocker_pids(&processes, &blocking_pids, current_pid)
        .into_iter().filter(|pid| !protected.contains(pid)).collect::<Vec<_>>();
    if confirmed.is_empty() {
        logger.warn(format!(
            "Файл {} остаётся занят, но среди подтверждённых Restart Manager PID нет известных процессов Jupiter; принудительное завершение не выполняется",
            path.display()
        ));
        return Ok(0);
    }

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut stopped = 0usize;
    for pid in confirmed {
        let Some(process) = by_pid.get(&pid) else {
            continue;
        };
        // Recheck service ownership immediately before forced termination:
        // the target process may have become an SCM-managed service meanwhile.
        let fresh_protected = services::service_pids()?;
        if fresh_protected.contains(&pid) {
            logger.warn(format!("Нельзя завершить PID {}: он принадлежит службе Windows", pid));
            continue;
        }
        if is_chp(process) && has_protected_descendant(pid, &processes, &fresh_protected) {
            logger.warn(format!("Нельзя завершить дерево chp.exe PID {}: внутри работает Windows-служба", pid));
            continue;
        }
        logger.warn(format!(
            "После 3 неудачных попыток Restart Manager подтвердил блокировку файла {} процессом {}. Выполняется принудительное завершение через taskkill",
            path.display(),
            process_label(process)
        ));

        log_domino8_before_termination(process, logger, "");

        let mut command = hidden("taskkill.exe");
        command.arg("/F");
        if is_chp(process) {
            command.arg("/T");
        }
        command.args(["/PID", &pid.to_string()]);
        match command.output() {
            Ok(output) if output.status.success() => {
                stopped += 1;
                logger.info(format!(
                    "Принудительно остановлен через taskkill блокирующий процесс: {}",
                    process_label(process)
                ));
            }
            Ok(_) => logger.warn(format!(
                "taskkill не подтвердил остановку блокирующего PID {}. Доступ к файлу будет проверен повторно",
                pid
            )),
            Err(error) => logger.warn(format!(
                "Не удалось выполнить taskkill для блокирующего PID {}: {}",
                pid, error
            )),
        }
    }

    Ok(stopped)
}

fn restart_manager_target_pids(processes: &[ProcessInfo], target: &Path) -> HashSet<u32> {
    let current_pid = unsafe { GetCurrentProcessId() };
    let unknown_names: HashSet<String> = processes
        .iter()
        .filter(|process| process.pid != current_pid)
        .filter(|process| process.path.is_none() && is_known_jupiter_name(&process.name))
        .map(|process| process.name.to_lowercase())
        .collect();

    if unknown_names.is_empty() {
        return HashSet::new();
    }

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut result = HashSet::new();

    for process_name in unknown_names {
        // Known Jupiter executables normally live in BIN. The root candidate is kept for
        // installations where a helper executable was placed directly in JUPITER.
        let mut resources = vec![
            target.join("BIN").join(&process_name),
            target.join(&process_name),
        ];
        resources.sort();
        resources.dedup();

        for resource in resources {
            if !resource.is_file() {
                continue;
            }
            let Some(details) = locking_processes_text(&resource) else {
                continue;
            };
            for pid in restart_manager_pids(&details) {
                if pid == current_pid {
                    continue;
                }
                let Some(process) = by_pid.get(&pid) else {
                    continue;
                };
                // Never turn the fallback into a name-wide kill. The PID must be returned by
                // Restart Manager for the exact executable file and Toolhelp must report the
                // expected executable name. Readable paths continue to use the normal path rule.
                if process.path.is_none() && process.name.eq_ignore_ascii_case(&process_name) {
                    result.insert(pid);
                }
            }
        }
    }

    result
}

fn target_pid_sets(processes: &[ProcessInfo], target: &Path) -> (HashSet<u32>, HashSet<u32>) {
    let direct = direct_target_pids(processes, target);
    let mut restart_manager = restart_manager_target_pids(processes, target);
    restart_manager.retain(|pid| !direct.contains(pid));

    let mut all = direct;
    all.extend(restart_manager.iter().copied());
    (all, restart_manager)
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

fn related_chp_pids(processes: &[ProcessInfo], direct: &HashSet<u32>, protected: &HashSet<u32>) -> HashSet<u32> {
    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let mut result = HashSet::new();

    for pid in direct {
        let Some(process) = by_pid.get(pid) else {
            continue;
        };
        if is_chp(process) && !protected.contains(&process.pid) {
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
            if is_chp(parent) && !protected.contains(&parent.pid) {
                result.insert(parent.pid);
            }
            parent_pid = parent.parent_pid;
        }
    }
    result
}

fn has_protected_descendant(pid: u32, processes: &[ProcessInfo], protected: &HashSet<u32>) -> bool {
    protected.iter().any(|service_pid| {
        let mut parent_id = *service_pid;
        let mut seen = HashSet::new();
        for _ in 0..32 {
            if !seen.insert(parent_id) { break; }
            let Some(info) = processes.iter().find(|p| p.pid == parent_id) else { break; };
            if info.parent_pid == pid { return true; }
            parent_id = info.parent_pid;
            if parent_id == 0 { break; }
        }
        false
    })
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

// Read the actual Windows command line while the process still exists.
// This information is not available from Toolhelp's PROCESSENTRY32W snapshot.
fn domino8_command_line(pid: u32) -> Result<String, String> {
    let script = format!(
        "[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false); \
         $p = Get-WmiObject -Class Win32_Process -Filter 'ProcessId = {}' -ErrorAction Stop; \
         if ($null -eq $p -or $null -eq $p.CommandLine) {{ exit 2 }}; \
         [Console]::Write($p.CommandLine)",
        pid
    );
    let mut child = hidden("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("не удалось запустить PowerShell: {}", error))?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| format!("не удалось прочитать вывод PowerShell: {}", error))?;
                if !status.success() {
                    return Err(format!("WMI не вернул командную строку (код {})", status));
                }
                let line = String::from_utf8_lossy(&output.stdout).into_owned();
                if line.trim().is_empty() {
                    return Err("командная строка отсутствует или недоступна".to_string());
                }
                return Ok(line);
            }
            Ok(None) if started.elapsed() < Duration::from_secs(8) => {
                thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("таймаут получения командной строки (8 секунд)".to_string());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("ошибка ожидания PowerShell: {}", error));
            }
        }
    }
}

fn log_domino8_before_termination(process: &ProcessInfo, logger: &Arc<Logger>, prefix: &str) {
    if !process.name.eq_ignore_ascii_case("domino8.exe") {
        return;
    }
    let label = process_label(process);
    match domino8_command_line(process.pid) {
        Ok(line) => {
            // Keep log records on one line even if the arguments contain line breaks.
            let line = line.replace('\r', "\\r").replace('\n', "\\n");
            logger.info(format!(
                "{}domino8.exe перед завершением: {} | CommandLine: {}",
                prefix, label, line
            ));
        }
        Err(error) => logger.warn(format!(
            "{}domino8.exe перед завершением: {} | CommandLine: недоступна ({})",
            prefix, label, error
        )),
    }
}

fn is_descendant_of(
    mut pid: u32,
    ancestor_pid: u32,
    by_pid: &HashMap<u32, &ProcessInfo>,
) -> bool {
    let mut visited = HashSet::new();
    for _ in 0..32 {
        let Some(info) = by_pid.get(&pid) else {
            return false;
        };
        pid = info.parent_pid;
        if pid == ancestor_pid {
            return true;
        }
        if pid == 0 || !visited.insert(pid) {
            return false;
        }
    }
    false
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
    // Always enumerate SCM before terminating anything. If SCM is unavailable,
    // fail closed rather than risk killing a Windows service process.
    let protected = services::service_pids()?;
    let (candidate_pids, restart_manager) = target_pid_sets(&processes, target);
    let direct: HashSet<u32> = candidate_pids
        .difference(&protected).copied().collect();
    if direct.is_empty() {
        return Ok(0);
    }

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let chp_pids = related_chp_pids(&processes, &direct, &protected);
    // /T terminates every descendant: never use it if that tree includes
    // a service PID, even when the chp.exe parent itself is not a service.
    let chp_pids: HashSet<u32> = chp_pids.into_iter()
        .filter(|pid| !has_protected_descendant(*pid, &processes, &protected))
        .collect();
    let prefix = if guard { "Guard: " } else { "" };
    let mut logged_domino8 = HashSet::new();

    let mut rm_sorted: Vec<u32> = restart_manager.iter().copied().collect();
    rm_sorted.sort_unstable();
    for pid in &rm_sorted {
        if let Some(process) = by_pid.get(pid) {
            logger.info(format!(
                "{}Restart Manager подтвердил принадлежность процесса текущему Jupiter: {}",
                prefix,
                process_label(process)
            ));
        }
    }

    let mut chp_sorted: Vec<u32> = chp_pids.iter().copied().collect();
    chp_sorted.sort_unstable();
    for pid in &chp_sorted {
        if let Some(process) = by_pid.get(pid) {
            // /T must never reach a service, even if the service was started
            // immediately after our initial SCM snapshot.
            let latest_service_pids = services::service_pids()?;
            if latest_service_pids.contains(pid)
                || has_protected_descendant(*pid, &processes, &latest_service_pids)
            {
                logger.warn(format!("{}Пропущено дерево chp.exe PID {}: в дереве есть Windows-служба", prefix, pid));
                continue;
            }
            // taskkill /T can also close domino8.exe descendants. Capture their
            // command lines before terminating the parent process.
            for child in &processes {
                if child.name.eq_ignore_ascii_case("domino8.exe")
                    && is_descendant_of(child.pid, *pid, &by_pid)
                    && logged_domino8.insert(child.pid)
                {
                    log_domino8_before_termination(child, logger, prefix);
                }
            }
            terminate_chp_tree(process, logger, guard);
        }
    }

    let mut direct_sorted: Vec<u32> = direct.iter().copied().collect();
    direct_sorted.sort_unstable();
    for pid in direct_sorted {
        if chp_pids.contains(&pid) {
            continue;
        }
        if let Some(process) = by_pid.get(&pid) {
            // Service PIDs were removed from the candidates above.
            // Recheck only Restart Manager fallback PIDs, which may not have
            // readable paths. Do not enumerate SCM once per ordinary process.
            if restart_manager.contains(&pid) && services::service_pids()?.contains(&pid) {
                logger.warn(format!("{}Пропущен процесс службы Windows: PID {}", prefix, pid));
                continue;
            }
            if process.name.eq_ignore_ascii_case("domino8.exe") && logged_domino8.insert(pid) {
                log_domino8_before_termination(process, logger, prefix);
            }
            if restart_manager.contains(&pid) {
                match hidden("taskkill.exe")
                    .args(["/F", "/PID", &pid.to_string()])
                    .output()
                {
                    Ok(output) if output.status.success() => logger.info(format!(
                        "{}остановлен через taskkill процесс текущего Jupiter: {}",
                        prefix,
                        process_label(process)
                    )),
                    Ok(_) => logger.warn(format!(
                        "{}taskkill не подтвердил остановку PID {}. Состояние будет проверено повторно",
                        prefix, pid
                    )),
                    Err(error) => logger.warn(format!(
                        "{}не удалось выполнить taskkill для PID {}: {}",
                        prefix, pid, error
                    )),
                }
            } else if terminate_pid(pid) {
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
    let (direct, _) = target_pid_sets(&processes, target);
    // Remaining service processes count as blockers. Never pretend they're
    // stopped simply because they're protected from taskkill.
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
    let unknown_jupiter_processes = first_snapshot
        .iter()
        .filter(|process| process.path.is_none() && is_known_jupiter_name(&process.name))
        .count();
    for process in &first_snapshot {
        if process.path.is_none() && is_known_jupiter_name(&process.name) {
            logger.warn(format!(
                "Не удалось определить путь процесса {} PID {} (Session {:?}); будет выполнена проверка Restart Manager по точному EXE текущего Jupiter",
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
                if unknown_jupiter_processes > 0 {
                    logger.warn(format!(
                        "Процессы текущей установки по доступному полному пути не подтверждены. Обнаружено процессов Jupiter с недоступным путём: {}. Они будут дополнительно проверяться по блокировкам файлов патча",
                        unknown_jupiter_processes
                    ));
                } else {
                    logger.info("Процессы текущей установки Jupiter не запущены");
                }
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
    pub fn start(target: &Path, monitored_services: Vec<String>, logger: &Arc<Logger>) -> Result<Self, String> {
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
                // Service restarts are handled through SCM, never by killing
                // the service's PID. Ordinary Jupiter processes remain guarded.
                if let Err(error) = services::stop_restarted_services(&monitored_services, &thread_logger) {
                    thread_logger.warn(format!("Guard: не удалось остановить службу через SCM: {}", error));
                }
                match terminate_matching_once(&target, &thread_logger, true) {
                    Ok(_) => warned = false,
                    Err(error) => {
                        if !warned {
                            thread_logger
                                .warn(format!("Guard не смог проверить процессы: {}", error));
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

const RM_SESSION_KEY_LEN: usize = 32;
const CCH_RM_MAX_APP_NAME: usize = 255;
const CCH_RM_MAX_SVC_NAME: usize = 63;
const ERROR_MORE_DATA_LOCAL: u32 = 234;

#[repr(C)]
#[derive(Copy, Clone)]
struct RmUniqueProcess {
    process_id: u32,
    process_start_time_low: u32,
    process_start_time_high: u32,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RmProcessInfo {
    process: RmUniqueProcess,
    app_name: [u16; CCH_RM_MAX_APP_NAME + 1],
    service_short_name: [u16; CCH_RM_MAX_SVC_NAME + 1],
    application_type: i32,
    app_status: u32,
    ts_session_id: u32,
    restartable: i32,
}

#[link(name = "rstrtmgr")]
extern "system" {
    fn RmStartSession(session_handle: *mut u32, session_flags: u32, session_key: *mut u16) -> u32;
    fn RmRegisterResources(
        session_handle: u32,
        file_count: u32,
        file_names: *const *const u16,
        app_count: u32,
        applications: *const RmUniqueProcess,
        service_count: u32,
        service_names: *const *const u16,
    ) -> u32;
    fn RmGetList(
        session_handle: u32,
        proc_info_needed: *mut u32,
        proc_info: *mut u32,
        affected_apps: *mut RmProcessInfo,
        reboot_reasons: *mut u32,
    ) -> u32;
    fn RmEndSession(session_handle: u32) -> u32;
}

pub fn locking_processes_text(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }

    unsafe {
        let mut session = 0u32;
        let mut key = [0u16; RM_SESSION_KEY_LEN + 1];
        if RmStartSession(&mut session, 0, key.as_mut_ptr()) != 0 {
            return None;
        }

        let path_w = wide(path.as_os_str());
        let file_ptrs = [path_w.as_ptr()];
        let register =
            RmRegisterResources(session, 1, file_ptrs.as_ptr(), 0, null_mut(), 0, null_mut());
        if register != 0 {
            let _ = RmEndSession(session);
            return None;
        }

        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reasons = 0u32;
        let first = RmGetList(session, &mut needed, &mut count, null_mut(), &mut reasons);
        if first != ERROR_MORE_DATA_LOCAL || needed == 0 {
            let _ = RmEndSession(session);
            return None;
        }

        let empty: RmProcessInfo = zeroed();
        let mut processes = vec![empty; needed as usize];
        count = needed;
        let second = RmGetList(
            session,
            &mut needed,
            &mut count,
            processes.as_mut_ptr(),
            &mut reasons,
        );
        let _ = RmEndSession(session);
        if second != 0 || count == 0 {
            return None;
        }

        let details = processes
            .iter()
            .take(count as usize)
            .map(|process| {
                let app = utf16_z(&process.app_name);
                let app = if app.trim().is_empty() {
                    process_path(process.process.process_id)
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "неизвестный процесс".to_string())
                } else {
                    app
                };
                format!(
                    "{} (PID {}, Session {})",
                    app, process.process.process_id, process.ts_session_id
                )
            })
            .collect::<Vec<_>>();
        if details.is_empty() {
            None
        } else {
            Some(details.join("; "))
        }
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
        let chp = related_chp_pids(&processes, &direct, &HashSet::new());
        assert!(chp.contains(&100));
        let protected: HashSet<u32> = [102].iter().copied().collect();
        assert!(has_protected_descendant(100, &processes, &protected));
        let safe_chp = related_chp_pids(&processes, &direct, &protected);
        assert!(safe_chp.contains(&100));
        // chp.exe PID 100 cannot be sent /T because the tree includes PID 102.
    }

    #[test]
    fn domino8_descendants_are_identified_before_chp_tree_kill() {
        let processes = vec![
            ProcessInfo {
                pid: 100,
                parent_pid: 1,
                name: "chp.exe".into(),
                path: None,
                session_id: Some(7),
            },
            ProcessInfo {
                pid: 101,
                parent_pid: 100,
                name: "cmd.exe".into(),
                path: None,
                session_id: Some(7),
            },
            ProcessInfo {
                pid: 102,
                parent_pid: 101,
                name: "domino8.exe".into(),
                path: Some(PathBuf::from(r"C:\JP\JUPITER\BIN\domino8.exe")),
                session_id: Some(7),
            },
            ProcessInfo {
                pid: 103,
                parent_pid: 1,
                name: "domino8.exe".into(),
                path: None,
                session_id: Some(8),
            },
        ];
        let by_pid = processes.iter().map(|p| (p.pid, p)).collect::<HashMap<_, _>>();
        assert!(is_descendant_of(102, 100, &by_pid));
        assert!(!is_descendant_of(103, 100, &by_pid));
    }

    #[test]
    fn restart_manager_pid_parser_extracts_multiple_pids() {
        let pids = restart_manager_pids(
            "domino8.exe (PID 18488, Session 8); domino8.exe (PID 20276, Session 12)",
        );
        assert_eq!(pids.len(), 2);
        assert!(pids.contains(&18488));
        assert!(pids.contains(&20276));
    }

    #[test]
    fn lock_fallback_selects_only_confirmed_known_jupiter_pids() {
        let processes = vec![
            ProcessInfo {
                pid: 10,
                parent_pid: 1,
                name: "domino8.exe".into(),
                path: None,
                session_id: Some(100),
            },
            ProcessInfo {
                pid: 11,
                parent_pid: 1,
                name: "notepad.exe".into(),
                path: None,
                session_id: Some(100),
            },
            ProcessInfo {
                pid: 12,
                parent_pid: 1,
                name: "domino8.exe".into(),
                path: None,
                session_id: Some(101),
            },
        ];
        let blocking = [10u32, 11u32].iter().copied().collect::<HashSet<_>>();
        let selected = confirmed_known_blocker_pids(&processes, &blocking, 999);
        assert_eq!(selected, vec![10]);
    }
}
