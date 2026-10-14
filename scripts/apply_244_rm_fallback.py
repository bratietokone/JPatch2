from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(path: Path, old: str, new: str, label: str) -> None:
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:120]!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


# Version.
replace_once(ROOT / "Cargo.toml", 'version = "2.4.3"', 'version = "2.4.4"', "Cargo.toml version")
replace_once(
    ROOT / "Cargo.lock",
    'name = "jpatch2"\nversion = "2.4.3"',
    'name = "jpatch2"\nversion = "2.4.4"',
    "Cargo.lock root package version",
)
replace_once(ROOT / "build.rs", 'version="2.4.3.0"', 'version="2.4.4.0"', "manifest version")
replace_once(ROOT / "build.rs", 'res.set("FileVersion", "2.4.3.0");', 'res.set("FileVersion", "2.4.4.0");', "file version")
replace_once(ROOT / "build.rs", 'res.set("ProductVersion", "2.4.3.0");', 'res.set("ProductVersion", "2.4.4.0");', "product version")

# Process fallback: when QueryFullProcessImageNameW cannot read a process from another RDP/RDS
# session, ask Restart Manager about the exact executable file in the selected Jupiter.
windows = ROOT / "src" / "windows_util.rs"
text = windows.read_text(encoding="utf-8")

helper_anchor = "fn direct_target_pids(processes: &[ProcessInfo], target: &Path) -> HashSet<u32> {"
if helper_anchor not in text:
    raise RuntimeError("direct_target_pids anchor not found")
helper = r'''fn restart_manager_pids(details: &str) -> HashSet<u32> {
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

fn target_pid_sets(
    processes: &[ProcessInfo],
    target: &Path,
) -> (HashSet<u32>, HashSet<u32>) {
    let direct = direct_target_pids(processes, target);
    let mut restart_manager = restart_manager_target_pids(processes, target);
    restart_manager.retain(|pid| !direct.contains(pid));

    let mut all = direct;
    all.extend(restart_manager.iter().copied());
    (all, restart_manager)
}

'''
text = text.replace(helper_anchor, helper + helper_anchor, 1)

old_terminate_start = text.index("fn terminate_matching_once(")
old_remaining_start = text.index("fn remaining_target_processes", old_terminate_start)
new_terminate = r'''fn terminate_matching_once(
    target: &Path,
    logger: &Arc<Logger>,
    guard: bool,
) -> Result<usize, String> {
    let processes = enumerate_processes()?;
    let (direct, restart_manager) = target_pid_sets(&processes, target);
    if direct.is_empty() {
        return Ok(0);
    }

    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    let chp_pids = related_chp_pids(&processes, &direct);
    let prefix = if guard { "Guard: " } else { "" };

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

'''
text = text[:old_terminate_start] + new_terminate + text[old_remaining_start:]

old_remaining_start = text.index("fn remaining_target_processes")
old_stop_start = text.index("pub fn stop_jupiter_processes_for_target", old_remaining_start)
new_remaining = r'''fn remaining_target_processes(target: &Path) -> Result<Vec<ProcessInfo>, String> {
    let processes = enumerate_processes()?;
    let (direct, _) = target_pid_sets(&processes, target);
    Ok(processes
        .into_iter()
        .filter(|process| direct.contains(&process.pid))
        .collect())
}

'''
text = text[:old_remaining_start] + new_remaining + text[old_stop_start:]

old_warning = 'Не удалось определить путь процесса {} PID {} (Session {:?}); по одному имени процесс завершаться не будет'
new_warning = 'Не удалось определить путь процесса {} PID {} (Session {:?}); будет выполнена проверка Restart Manager по точному EXE текущего Jupiter'
if old_warning not in text:
    raise RuntimeError("unknown-path warning not found")
text = text.replace(old_warning, new_warning, 1)

# Regression test for the parser used by the exact-resource Restart Manager fallback.
last_close = text.rfind("\n}")
if last_close < 0:
    raise RuntimeError("tests module closing brace not found")
new_test = r'''

    #[test]
    fn restart_manager_pid_parser_extracts_multiple_pids() {
        let pids = restart_manager_pids(
            "domino8.exe (PID 18488, Session 8); domino8.exe (PID 20276, Session 12)",
        );
        assert_eq!(pids.len(), 2);
        assert!(pids.contains(&18488));
        assert!(pids.contains(&20276));
    }
'''
text = text[:last_close] + new_test + text[last_close:]
windows.write_text(text, encoding="utf-8")

# README.
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
text = text.replace("Текущая версия: **2.4.3**.", "Текущая версия: **2.4.4**.", 1)
needle = "После успешного создания и проверки backup JPatch2 останавливает процессы **только текущей установки**. Принадлежность определяется по полному пути EXE внутри обновляемой папки `JUPITER`; совпадения одного имени процесса недостаточно."
replacement = needle + "\n\nЕсли Windows не позволяет прочитать полный путь известного процесса (`domino8.exe`, `run.exe`, `chp.exe`, `SWPlayer.exe`, `showfastreport.exe`) из другой RDP/RDS-сессии, JPatch2 использует Windows Restart Manager как fallback: запрашивает блокировщики **точного EXE-файла текущего Jupiter**, сверяет возвращённый PID с именем процесса и только после этого завершает конкретный PID через `taskkill /F /PID`. Для `chp.exe` сохраняется завершение дерева через `/T`. Глобального `taskkill /IM` по имени нет. Та же проверка используется process guard во время установки."
if needle not in text:
    raise RuntimeError("README process paragraph not found")
text = text.replace(needle, replacement, 1)
readme.write_text(text, encoding="utf-8")

# CHANGELOG.
changelog = ROOT / "CHANGELOG.md"
text = changelog.read_text(encoding="utf-8")
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
section = '''## 2.4.4 — 2026-10-14\n\n### Процессы в RDP/RDS-сессиях\n\n- Добавлен fallback через Windows Restart Manager для процессов известных Jupiter-приложений, полный путь которых нельзя получить через `QueryFullProcessImageNameW` в другой RDP/RDS-сессии.\n- Restart Manager запрашивается по **точному EXE-файлу выбранной установки Jupiter**; один только факт совпадения имени процесса по-прежнему недостаточен для завершения.\n- PID, подтверждённые Restart Manager для текущего Jupiter, завершаются через `taskkill /F /PID`; для `chp.exe` сохраняется `/T` и завершение дерева.\n- Process guard использует тот же fallback, поэтому повторный запуск `domino8.exe` из RDP/RDS-сессии во время установки также должен быть остановлен.\n- Проверка оставшихся процессов теперь учитывает как обычное определение по полному пути, так и PID, подтверждённые Restart Manager.\n- Глобальный `taskkill /IM` и завершение RDP-сессий не добавлялись.\n\n'''
if marker not in text:
    raise RuntimeError("CHANGELOG marker not found")
text = text.replace(marker, marker + section, 1)
changelog.write_text(text, encoding="utf-8")
