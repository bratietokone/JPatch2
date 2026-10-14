from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(path: Path, old: str, new: str, label: str) -> None:
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:180]!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


# Version.
replace_once(ROOT / "Cargo.toml", 'version = "2.4.5"', 'version = "2.4.6"', "Cargo.toml version")
replace_once(
    ROOT / "Cargo.lock",
    'name = "jpatch2"\nversion = "2.4.5"',
    'name = "jpatch2"\nversion = "2.4.6"',
    "Cargo.lock version",
)
replace_once(ROOT / "build.rs", 'version="2.4.5.0"', 'version="2.4.6.0"', "manifest version")
replace_once(ROOT / "build.rs", 'res.set("FileVersion", "2.4.5.0");', 'res.set("FileVersion", "2.4.6.0");', "file version")
replace_once(ROOT / "build.rs", 'res.set("ProductVersion", "2.4.5.0");', 'res.set("ProductVersion", "2.4.6.0");', "product version")

# windows_util.rs: safe force-kill fallback for exact locked file.
windows = ROOT / "src" / "windows_util.rs"
text = windows.read_text(encoding="utf-8")

anchor = '''fn restart_manager_target_pids(processes: &[ProcessInfo], target: &Path) -> HashSet<u32> {'''
if anchor not in text:
    raise RuntimeError("windows_util restart_manager_target_pids anchor not found")
helper = r'''fn confirmed_known_blocker_pids(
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
    let confirmed = confirmed_known_blocker_pids(&processes, &blocking_pids, current_pid);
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
        logger.warn(format!(
            "После 3 неудачных попыток Restart Manager подтвердил блокировку файла {} процессом {}. Выполняется принудительное завершение через taskkill",
            path.display(),
            process_label(process)
        ));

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

'''
text = text.replace(anchor, helper + anchor, 1)

old_snapshot = r'''    let first_snapshot = enumerate_processes()?;
    for process in &first_snapshot {
        if process.path.is_none() && is_known_jupiter_name(&process.name) {
            logger.warn(format!(
                "Не удалось определить путь процесса {} PID {} (Session {:?}); будет выполнена проверка Restart Manager по точному EXE текущего Jupiter",
                process.name, process.pid, process.session_id
            ));
        }
    }
'''
new_snapshot = r'''    let first_snapshot = enumerate_processes()?;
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
'''
if old_snapshot not in text:
    raise RuntimeError("windows_util first_snapshot block not found")
text = text.replace(old_snapshot, new_snapshot, 1)

old_no_processes = r'''            if found == 0 && attempt == 1 {
                logger.info("Процессы текущей установки Jupiter не запущены");
            } else {
                logger.info("Процессы текущей установки Jupiter остановлены");
            }
'''
new_no_processes = r'''            if found == 0 && attempt == 1 {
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
'''
if old_no_processes not in text:
    raise RuntimeError("windows_util no-process message block not found")
text = text.replace(old_no_processes, new_no_processes, 1)

# Regression test: never turn file-lock fallback into a name-wide/global kill.
test_close = text.rfind("\n}")
if test_close < 0:
    raise RuntimeError("windows_util tests closing brace not found")
new_test = r'''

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
'''
text = text[:test_close] + new_test + text[test_close:]
windows.write_text(text, encoding="utf-8")

# zip_util.rs: three ordinary retries, then exact-file RM + taskkill fallback, then recheck.
zip_util = ROOT / "src" / "zip_util.rs"
text = zip_util.read_text(encoding="utf-8")

old_check = r'''fn check_existing_file_writable(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    clear_readonly(path, logger)?;
    let mut last_error = None;
    for attempt in 1..=4 {
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last_error = Some(error);
                if attempt < 4 {
                    thread::sleep(StdDuration::from_millis(250));
                }
            }
        }
    }
    let error = last_error.expect("write access retry must capture an error");
    Err(writable_error(path, &error))
}
'''
new_check = r'''fn try_open_existing_rw(path: &Path, attempts: usize) -> Result<(), io::Error> {
    let mut last_error = None;
    for attempt in 1..=attempts {
        match OpenOptions::new().read(true).write(true).open(path) {
            Ok(_) => return Ok(()),
            Err(error) => {
                last_error = Some(error);
                if attempt < attempts {
                    thread::sleep(StdDuration::from_millis(250));
                }
            }
        }
    }
    Err(last_error.expect("write access retry must capture an error"))
}

fn is_sharing_violation(error: &io::Error) -> bool {
    error.raw_os_error() == Some(32)
}

fn force_release_after_retries(path: &Path, error: &io::Error, logger: &Arc<Logger>) -> Result<bool, String> {
    if !is_sharing_violation(error) {
        return Ok(false);
    }
    logger.warn(format!(
        "3 попытки получить доступ к {} не увенчались успехом. Выполняется проверка блокировщиков через Restart Manager и принудительный taskkill подтверждённых процессов Jupiter",
        path.display()
    ));
    let stopped = windows_util::force_kill_locking_jupiter_processes(path, logger)?;
    if stopped == 0 {
        return Ok(false);
    }
    thread::sleep(StdDuration::from_millis(250));
    Ok(true)
}

fn check_existing_file_writable(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    clear_readonly(path, logger)?;
    match try_open_existing_rw(path, 3) {
        Ok(()) => Ok(()),
        Err(error) => {
            if force_release_after_retries(path, &error, logger)? {
                match try_open_existing_rw(path, 3) {
                    Ok(()) => {
                        logger.info(format!(
                            "Доступ к файлу восстановлен после taskkill: {}",
                            path.display()
                        ));
                        return Ok(());
                    }
                    Err(after_taskkill) => return Err(writable_error(path, &after_taskkill)),
                }
            }
            Err(writable_error(path, &error))
        }
    }
}
'''
if old_check not in text:
    raise RuntimeError("zip_util check_existing_file_writable block not found")
text = text.replace(old_check, new_check, 1)

old_create = r'''fn create_patch_file(path: &Path, logger: &Arc<Logger>) -> Result<File, String> {
    if path.exists() && path.is_file() {
        clear_readonly(path, logger)?;
    }
    let mut last_error = None;
    for attempt in 1..=4 {
        match File::create(path) {
            Ok(file) => return Ok(file),
            Err(error) => {
                last_error = Some(error);
                if attempt < 4 {
                    thread::sleep(StdDuration::from_millis(250));
                }
            }
        }
    }
    let error = last_error.expect("create retry must capture an error");
    Err(format!(
        "Не удалось создать/заменить файл {}: {}{}",
        path.display(),
        error,
        lock_suffix(path)
    ))
}
'''
new_create = r'''fn try_create_patch_file(path: &Path, attempts: usize) -> Result<File, io::Error> {
    let mut last_error = None;
    for attempt in 1..=attempts {
        match File::create(path) {
            Ok(file) => return Ok(file),
            Err(error) => {
                last_error = Some(error);
                if attempt < attempts {
                    thread::sleep(StdDuration::from_millis(250));
                }
            }
        }
    }
    Err(last_error.expect("create retry must capture an error"))
}

fn create_patch_file(path: &Path, logger: &Arc<Logger>) -> Result<File, String> {
    if path.exists() && path.is_file() {
        clear_readonly(path, logger)?;
    }
    match try_create_patch_file(path, 3) {
        Ok(file) => Ok(file),
        Err(error) => {
            if force_release_after_retries(path, &error, logger)? {
                match try_create_patch_file(path, 3) {
                    Ok(file) => {
                        logger.info(format!(
                            "Файл успешно открыт для замены после taskkill: {}",
                            path.display()
                        ));
                        return Ok(file);
                    }
                    Err(after_taskkill) => {
                        return Err(format!(
                            "Не удалось создать/заменить файл {} после taskkill: {}{}",
                            path.display(),
                            after_taskkill,
                            lock_suffix(path)
                        ));
                    }
                }
            }
            Err(format!(
                "Не удалось создать/заменить файл {}: {}{}",
                path.display(),
                error,
                lock_suffix(path)
            ))
        }
    }
}
'''
if old_create not in text:
    raise RuntimeError("zip_util create_patch_file block not found")
text = text.replace(old_create, new_create, 1)
zip_util.write_text(text, encoding="utf-8")

# README.
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
text = text.replace("Текущая версия: **2.4.5**.", "Текущая версия: **2.4.6**.", 1)
needle = "Перед распаковкой JPatch2 больше не пытается открыть на запись каждый файл существующего `BIN / PROJECT / config`. Проверяются только назначения из выбранного ZIP-патча. Если целевой файл имеет атрибут read-only, атрибут снимается после успешного backup. При ошибке блокировки JPatch2 использует Windows Restart Manager и по возможности выводит имя процесса, PID и Session ID, удерживающие файл."
replacement = needle + "\n\nЕсли файл патча остаётся заблокированным (`Windows error 32`), JPatch2 сначала выполняет **3 обычные попытки** доступа с паузой. Только после трёх неудач Restart Manager запрашивается по **конкретному заблокированному файлу текущего JUPITER**. Если среди подтверждённых PID есть известный процесс Jupiter (`domino8.exe`, `run.exe`, `chp.exe`, `SWPlayer.exe`, `showfastreport.exe`), JPatch2 принудительно завершает именно этот PID через `taskkill /F /PID`; для `chp.exe` используется `/T`. После taskkill доступ проверяется повторно. Глобального `taskkill /IM` нет. Та же схема применяется, если блокировка возникла уже непосредственно во время распаковки."
if needle not in text:
    raise RuntimeError("README locking paragraph not found")
text = text.replace(needle, replacement, 1)
readme.write_text(text, encoding="utf-8")

# CHANGELOG.
changelog = ROOT / "CHANGELOG.md"
text = changelog.read_text(encoding="utf-8")
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
section = '''## 2.4.6 — 2026-10-15\n\n### Принудительное снятие блокировки после 3 попыток\n\n- Для существующего файла патча JPatch2 сначала выполняет 3 обычные попытки получить доступ с паузой между ними.\n- Если после трёх попыток сохраняется `Windows error 32` (sharing violation), Restart Manager запрашивается по конкретному заблокированному файлу текущей установки.\n- Только PID известных процессов Jupiter, подтверждённые Restart Manager как блокировщики этого файла, принудительно завершаются через `taskkill /F /PID`; для `chp.exe` используется `/T`.\n- После taskkill выполняется повторная проверка доступа. Глобального завершения процессов по имени не добавлено.\n- Тот же fallback работает при блокировке, возникшей непосредственно во время распаковки патча.\n- Сообщение о том, что процессы Jupiter не запущены, больше не выводится как безусловное, если обнаружены процессы Jupiter с недоступным полным путём.\n\n'''
if marker not in text:
    raise RuntimeError("CHANGELOG marker not found")
text = text.replace(marker, marker + section, 1)
changelog.write_text(text, encoding="utf-8")
