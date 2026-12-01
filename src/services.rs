// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

//! Windows Service Control Manager integration for managed Jupiter upgrades.
//! We never call TerminateProcess/taskkill on a Windows service PID.
use crate::logging::Logger;
use crate::windows_util::{path_is_inside, process_path};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use winapi::shared::minwindef::DWORD;
use winapi::um::winnt::SERVICE_WIN32;
use winapi::um::winsvc::{
    CloseServiceHandle, ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW,
    QueryServiceConfigW, QueryServiceStatusEx, StartServiceW, ENUM_SERVICE_STATUS_PROCESSW,
    QUERY_SERVICE_CONFIGW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_MANAGER_ENUMERATE_SERVICE, SC_STATUS_PROCESS_INFO, SERVICE_CONTROL_STOP,
    SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
    SERVICE_START_PENDING, SERVICE_STATE_ALL, SERVICE_STATUS, SERVICE_STATUS_PROCESS,
    SERVICE_STOP, SERVICE_STOPPED, SERVICE_STOP_PENDING,
};

const SERVICE_WAIT: Duration = Duration::from_secs(30);

struct ScHandle(SC_HANDLE);
impl Drop for ScHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseServiceHandle(self.0) };
        }
    }
}

fn win_err(context: &str) -> String {
    format!("{}: {}", context, std::io::Error::last_os_error())
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

unsafe fn read_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 32768 && *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

fn scm(access: DWORD) -> Result<ScHandle, String> {
    let raw = unsafe { OpenSCManagerW(null(), null(), access) };
    if raw.is_null() {
        Err(win_err("Не удалось подключиться к Service Control Manager"))
    } else {
        Ok(ScHandle(raw))
    }
}

fn open_service(scm: &ScHandle, name: &str, access: DWORD) -> Result<ScHandle, String> {
    let raw = unsafe { OpenServiceW(scm.0, wide(name).as_ptr(), access) };
    if raw.is_null() {
        Err(win_err(&format!("Нет доступа к службе '{}'", name)))
    } else {
        Ok(ScHandle(raw))
    }
}

#[derive(Clone)]
struct ServiceInfo {
    name: String,
    display_name: String,
    state: DWORD,
    pid: u32,
}

fn enumerate_services() -> Result<Vec<ServiceInfo>, String> {
    let manager = scm(SC_MANAGER_ENUMERATE_SERVICE)?;
    let mut resume: DWORD = 0;
    let mut result = Vec::new();

    // EnumServicesStatusEx has a 256 KiB buffer cap. Retain its resume handle
    // if a server has more services than will fit in one call.
    for _ in 0..256 {
        let words = (256 * 1024) / size_of::<usize>();
        let mut storage = vec![0usize; words];
        let mut needed: DWORD = 0;
        let mut returned: DWORD = 0;
        let old_resume = resume;
        let ok = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_STATE_ALL,
                storage.as_mut_ptr() as *mut u8,
                (storage.len() * size_of::<usize>()) as DWORD,
                &mut needed,
                &mut returned,
                &mut resume,
                null(),
            )
        };
        if ok == 0 && std::io::Error::last_os_error().raw_os_error() != Some(234) {
            return Err(win_err("Не удалось получить список Windows-служб"));
        }
        let data = storage.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW;
        for i in 0..(returned as usize) {
            let entry = unsafe { &*data.add(i) };
            result.push(ServiceInfo {
                name: unsafe { read_wide_ptr(entry.lpServiceName) },
                display_name: unsafe { read_wide_ptr(entry.lpDisplayName) },
                state: entry.ServiceStatusProcess.dwCurrentState,
                pid: entry.ServiceStatusProcess.dwProcessId,
            });
        }
        if ok != 0 {
            return Ok(result);
        }
        if returned == 0 || resume == old_resume {
            return Err("Не удалось перечислить все Windows-службы (список неполный)".into());
        }
    }
    Err("Превышено число страниц перечисления служб".into())
}

fn image_path(name: &str) -> Result<String, String> {
    let manager = scm(SC_MANAGER_CONNECT)?;
    let service = open_service(&manager, name, SERVICE_QUERY_CONFIG)?;
    let mut needed: DWORD = 0;
    unsafe { QueryServiceConfigW(service.0, null_mut(), 0, &mut needed) };
    if needed == 0 || needed > 1024 * 1024 {
        return Err(win_err(&format!("Не удалось определить путь службы '{}'", name)));
    }
    let words = (needed as usize + size_of::<usize>() - 1) / size_of::<usize>();
    let mut storage = vec![0usize; words];
    let ok = unsafe {
        QueryServiceConfigW(
            service.0,
            storage.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW,
            (storage.len() * size_of::<usize>()) as DWORD,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(win_err(&format!("Не удалось прочитать конфигурацию службы '{}'", name)));
    }
    let cfg = unsafe { &*(storage.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
    Ok(unsafe { read_wide_ptr(cfg.lpBinaryPathName) })
}

fn expand_variables(path: &str) -> String {
    // Service ImagePath may contain %SystemDrive% or other environment variables.
    let source = wide(path);
    let needed = unsafe {
        winapi::um::processenv::ExpandEnvironmentStringsW(source.as_ptr(), null_mut(), 0)
    };
    if needed == 0 || needed > 32768 {
        return path.to_owned();
    }
    let mut output = vec![0u16; needed as usize];
    let written = unsafe {
        winapi::um::processenv::ExpandEnvironmentStringsW(
            source.as_ptr(), output.as_mut_ptr(), output.len() as DWORD
        )
    };
    if written == 0 || written > output.len() as DWORD {
        return path.to_owned();
    }
    String::from_utf16_lossy(&output[..written.saturating_sub(1) as usize])
}

fn service_executable(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    if command.is_empty() {
        return None;
    }
    let expanded = expand_variables(command);
    let expanded = expanded.trim();
    let candidate = if let Some(after_quote) = expanded.strip_prefix('"') {
        after_quote.split('"').next().unwrap_or_default().trim()
    } else {
        let lower = expanded.to_ascii_lowercase();
        let end = lower.match_indices(".exe").find_map(|(index, _)| {
            let after = index + 4;
            if lower[after..].chars().next().map_or(true, |ch| ch.is_whitespace() || ch == '"') {
                Some(after)
            } else {
                None
            }
        })?;
        expanded[..end].trim()
    };
    if candidate.is_empty() {
        None
    } else {
        Some(PathBuf::from(candidate))
    }
}

fn service_belongs_to_target(info: &ServiceInfo, target: &Path) -> bool {
    if let Ok(command) = image_path(&info.name) {
        if let Some(exe) = service_executable(&command) {
            if path_is_inside(&exe, target) {
                return true;
            }
        }
    }
    info.pid != 0 && process_path(info.pid)
        .as_deref()
        .map(|path| path_is_inside(path, target))
        .unwrap_or(false)
}

pub fn service_pids() -> Result<HashSet<u32>, String> {
    Ok(enumerate_services()?
        .into_iter()
        .filter(|info| info.pid != 0)
        .map(|info| info.pid)
        .collect())
}

fn service_status(service: &ScHandle, name: &str) -> Result<SERVICE_STATUS_PROCESS, String> {
    let mut status: SERVICE_STATUS_PROCESS = unsafe { zeroed() };
    let mut needed: DWORD = 0;
    let ok = unsafe {
        QueryServiceStatusEx(
            service.0,
            SC_STATUS_PROCESS_INFO,
            &mut status as *mut _ as *mut u8,
            size_of::<SERVICE_STATUS_PROCESS>() as DWORD,
            &mut needed,
        )
    };
    if ok == 0 {
        Err(win_err(&format!("Не удалось прочитать состояние службы '{}'", name)))
    } else {
        Ok(status)
    }
}

fn wait_for_state(
    service: &ScHandle,
    name: &str,
    desired: DWORD,
) -> Result<(), String> {
    let started = Instant::now();
    loop {
        let state = service_status(service, name)?.dwCurrentState;
        if state == desired {
            return Ok(());
        }
        if started.elapsed() >= SERVICE_WAIT {
            return Err(format!("Служба '{}' не перешла в требуемое состояние {} за 30 секунд (состояние {})", name, desired, state));
        }
        let transitional = if desired == SERVICE_STOPPED {
            state == SERVICE_RUNNING || state == SERVICE_STOP_PENDING
        } else {
            state == SERVICE_STOPPED || state == SERVICE_START_PENDING
        };
        if !transitional {
            return Err(format!("Неожиданное состояние службы '{}': {} (ожидалось {})", name, state, desired));
        }
        thread::sleep(Duration::from_millis(250));
    }
}

fn stop_service(name: &str) -> Result<(), String> {
    let manager = scm(SC_MANAGER_CONNECT)?;
    let service = open_service(&manager, name, SERVICE_STOP | SERVICE_QUERY_STATUS)?;
    let state = service_status(&service, name)?.dwCurrentState;
    if state == SERVICE_STOPPED {
        return Ok(());
    }
    if state == SERVICE_STOP_PENDING {
        return wait_for_state(&service, name, SERVICE_STOPPED);
    }
    if state != SERVICE_RUNNING {
        return Err(format!("Служба '{}' имеет переходное/нестандартное состояние {}. Остановка отменена", name, state));
    }
    let mut status: SERVICE_STATUS = unsafe { zeroed() };
    let ok = unsafe { ControlService(service.0, SERVICE_CONTROL_STOP, &mut status) };
    if ok == 0 {
        return Err(win_err(&format!("Не удалось корректно остановить службу '{}'", name)));
    }
    wait_for_state(&service, name, SERVICE_STOPPED)
}

fn start_service(name: &str) -> Result<(), String> {
    let manager = scm(SC_MANAGER_CONNECT)?;
    let service = open_service(&manager, name, SERVICE_START | SERVICE_QUERY_STATUS)?;
    let state = service_status(&service, name)?.dwCurrentState;
    if state == SERVICE_RUNNING {
        return Ok(());
    }
    if state == SERVICE_START_PENDING {
        return wait_for_state(&service, name, SERVICE_RUNNING);
    }
    if state != SERVICE_STOPPED {
        return Err(format!("Неожиданное состояние службы '{}' при восстановлении: {}", name, state));
    }
    if unsafe { StartServiceW(service.0, 0, null_mut()) } == 0 {
        return Err(win_err(&format!("Не удалось запустить службу '{}'", name)));
    }
    wait_for_state(&service, name, SERVICE_RUNNING)
}

pub fn stop_restarted_services(names: &[String], logger: &Arc<Logger>) -> Result<(), String> {
    if names.is_empty() {
        return Ok(());
    }
    let services = enumerate_services()?;
    for info in services {
        if !names.iter().any(|name| info.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        if info.state == SERVICE_RUNNING || info.state == SERVICE_STOP_PENDING {
            logger.warn(format!("Process Guard: служба '{}' вновь запущена; остановка через SCM", info.name));
            stop_service(&info.name)?;
        } else if info.state != SERVICE_STOPPED {
            return Err(format!("Process Guard: служба '{}' находится в переходном состоянии {}; безопасная остановка не подтверждена", info.name, info.state));
        }
    }
    Ok(())
}

pub struct StoppedServices {
    names: Vec<String>,
    originally_running: HashSet<String>,
    logger: Arc<Logger>,
    restored: bool,
}

impl StoppedServices {
    pub fn stop_for_update(
        target: &Path,
        logger: &Arc<Logger>,
        running_across_retries: &mut HashSet<String>,
    ) -> Result<Self, String> {
        let all = enumerate_services()?;
        let selected: Vec<_> = all.into_iter()
            .filter(|info| service_belongs_to_target(info, target))
            .collect();
        let mut guard = Self {
            names: selected.iter().map(|item| item.name.clone()).collect(),
            originally_running: running_across_retries.clone(),
            logger: Arc::clone(logger),
            restored: false,
        };
        if selected.is_empty() {
            logger.info("Windows-службы текущей установки Jupiter не обнаружены");
            return Ok(guard);
        }
        logger.info(format!("Найдено Windows-служб текущего Jupiter: {}", selected.len()));
        for item in selected {
            logger.info(format!("Служба: '{}' ({}) | состояние: {} | PID: {}",
                item.name, item.display_name, item.state, item.pid));
            if item.state == SERVICE_STOPPED {
                continue;
            }
            if item.state != SERVICE_RUNNING && item.state != SERVICE_STOP_PENDING {
                let reason = format!("Небезопасное состояние службы '{}': {}. Обновление отменено", item.name, item.state);
                let recovery = guard.restore();
                return Err(append_recovery_error(reason, recovery));
            }
            if item.state == SERVICE_RUNNING {
                guard.originally_running.insert(item.name.clone());
                running_across_retries.insert(item.name.clone());
            }
            logger.info(format!("Корректная остановка службы '{}' через SCM", item.name));
            if let Err(error) = stop_service(&item.name) {
                let recovery = guard.restore();
                return Err(append_recovery_error(error, recovery));
            }
            logger.info(format!("Служба '{}' остановлена (STOPPED)", item.name));
        }
        Ok(guard)
    }

    pub fn monitored_names(&self) -> Vec<String> {
        self.names.clone()
    }

    pub fn restore(&mut self) -> Result<(), String> {
        self.restored = true;
        let mut failures = Vec::new();
        // Restore in reverse stop order so dependent services have a chance to
        // restart after the services on which they depend.
        for name in self.names.iter().rev().chain(
            self.originally_running.iter().filter(|name| !self.names.iter().any(|s| s.eq_ignore_ascii_case(name)))
        ) {
            if !self.originally_running.contains(name) {
                continue;
            }
            self.logger.info(format!("Восстановление ранее работавшей службы '{}'", name));
            match start_service(name) {
                Ok(()) => self.logger.info(format!("Служба '{}' запущена (RUNNING)", name)),
                Err(error) => {
                    self.logger.error(error.clone());
                    failures.push(error);
                }
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(format!("Не удалось восстановить Windows-службы: {}", failures.join("; ")))
        }
    }
}

impl Drop for StoppedServices {
    fn drop(&mut self) {
        if !self.restored {
            if let Err(error) = self.restore() {
                self.logger.error(format!("Аварийное восстановление служб: {}", error));
            }
        }
    }
}

pub fn append_recovery_error(error: String, recovery: Result<(), String>) -> String {
    match recovery {
        Ok(()) => error,
        Err(recovery_error) => format!("{}. {}", error, recovery_error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scm_enumeration_is_readable_without_changing_services() {
        let services = enumerate_services().expect("SCM enumeration should succeed");
        assert!(!services.is_empty(), "Windows should expose at least one service");
    }

    #[test]
    fn image_paths_parse_quoted_and_unquoted_executables() {
        assert_eq!(
            service_executable(r#""C:\JP 1\JUPITER\BIN\scheduler.exe" -run"#),
            Some(PathBuf::from(r"C:\JP 1\JUPITER\BIN\scheduler.exe"))
        );
        assert_eq!(
            service_executable(r"C:\JP 1\JUPITER\BIN\worker.exe --service"),
            Some(PathBuf::from(r"C:\JP 1\JUPITER\BIN\worker.exe"))
        );
        assert_eq!(service_executable(r"C:\Windows\system32\svchost.exe -k group"),
            Some(PathBuf::from(r"C:\Windows\system32\svchost.exe")));
        assert_eq!(service_executable("not-a-binary"), None);
    }

    #[test]
    fn matching_service_paths_do_not_cross_installation_roots() {
        let exe = service_executable(r#""C:\JP1\JUPITER\BIN\worker.exe" --service"#).unwrap();
        assert!(path_is_inside(&exe, Path::new(r"C:\JP1\JUPITER")));
        assert!(!path_is_inside(&exe, Path::new(r"C:\JP10\JUPITER")));
    }
}
