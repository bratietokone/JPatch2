from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(text: str, old: str, new: str, label: str) -> str:
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:160]!r}")
    return text.replace(old, new, 1)


# --- zip_util.rs: patch-scoped access checks, readonly handling and lock diagnostics.
path = ROOT / "src" / "zip_util.rs"
text = path.read_text(encoding="utf-8")
text = replace_once(
    text,
    "use crate::logging::Logger;",
    "use crate::logging::Logger;\nuse crate::windows_util;",
    "zip_util windows_util import",
)
text = replace_once(
    text,
    "use std::fs::{self, File, OpenOptions};\nuse std::io::{self, Write};\nuse std::path::{Component, Path, PathBuf};\nuse std::sync::Arc;",
    "use std::collections::HashSet;\nuse std::fs::{self, File, OpenOptions};\nuse std::io::{self, Write};\nuse std::path::{Component, Path, PathBuf};\nuse std::sync::Arc;\nuse std::thread;\nuse std::time::Duration as StdDuration;",
    "zip_util imports",
)

old_access = '''pub fn check_rw_access(target: &Path, logger: &Arc<Logger>) -> Result<(), String> {\n    logger.info("Проверка доступа к файлам BIN / PROJECT / config");\n    for root in ["BIN", "PROJECT", "config"] {\n        check_tree_rw(&target.join(root))?;\n    }\n    logger.info("Проверка доступа: OK");\n    Ok(())\n}\n\nfn check_tree_rw(path: &Path) -> Result<(), String> {\n    for entry in fs::read_dir(path).map_err(|e| format!("{}: {}", path.display(), e))? {\n        let entry = entry.map_err(|e| e.to_string())?;\n        let p = entry.path();\n        let ft = entry.file_type().map_err(|e| format!("{}: {}", p.display(), e))?;\n        if ft.is_dir() { check_tree_rw(&p)?; }\n        else if ft.is_file() {\n            OpenOptions::new().read(true).write(true).open(&p)\n                .map_err(|e| format!("Нет доступа на чтение/запись к {}: {}", p.display(), e))?;\n        }\n    }\n    Ok(())\n}\n'''

new_access = r'''#[derive(Clone, Debug)]
struct PatchDestination {
    relative: PathBuf,
    is_dir: bool,
}

fn patch_destinations(path: &Path) -> Result<Vec<PatchDestination>, String> {
    let f = File::open(path)
        .map_err(|e| format!("Не удалось открыть архив обновления {}: {}", path.display(), e))?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Архив обновления поврежден: {}", e))?;
    let mut result = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(|e| format!("Ошибка чтения ZIP: {}", e))?;
        let decoded = decode_zip_name(entry.name_raw());
        result.push(PatchDestination {
            relative: safe_relative(&decoded)?,
            is_dir: entry.is_dir() || decoded.ends_with('/') || decoded.ends_with('\\'),
        });
    }
    Ok(result)
}

fn clear_readonly(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    let metadata = fs::metadata(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    let mut permissions = metadata.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)
            .map_err(|e| format!("Не удалось снять атрибут 'только чтение' с {}: {}", path.display(), e))?;
        logger.info(format!("Снят атрибут 'только чтение': {}", path.display()));
    }
    Ok(())
}

fn lock_suffix(path: &Path) -> String {
    windows_util::locking_processes_text(path)
        .map(|details| format!(" Блокирующие процессы: {}", details))
        .unwrap_or_default()
}

fn writable_error(path: &Path, error: &io::Error) -> String {
    format!(
        "Нет доступа для замены файла {}: {}{}",
        path.display(),
        error,
        lock_suffix(path)
    )
}

fn check_existing_file_writable(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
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

fn nearest_existing_dir(path: &Path) -> Option<PathBuf> {
    let mut current = path;
    loop {
        if current.is_dir() {
            return Some(current.to_path_buf());
        }
        current = current.parent()?;
    }
}

fn check_directory_writable(dir: &Path, serial: usize) -> Result<(), String> {
    let probe = dir.join(format!(
        ".jpatch2-write-test-{}-{}.tmp",
        std::process::id(),
        serial
    ));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(file) => {
            drop(file);
            fs::remove_file(&probe)
                .map_err(|e| format!("Не удалось удалить проверочный файл {}: {}", probe.display(), e))?;
            Ok(())
        }
        Err(error) => Err(format!(
            "Нет доступа для создания файлов в каталоге {}: {}",
            dir.display(),
            error
        )),
    }
}

pub fn check_patch_write_access(
    patch: &Path,
    target: &Path,
    logger: &Arc<Logger>,
) -> Result<(), String> {
    logger.info("Проверка доступа только к файлам и каталогам из ZIP-патча");
    let destinations = patch_destinations(patch)?;
    let mut checked_dirs = HashSet::<PathBuf>::new();
    let mut existing_files = 0usize;
    let mut directory_probes = 0usize;

    for destination in destinations {
        let out = target.join(&destination.relative);
        if destination.is_dir {
            if out.exists() && !out.is_dir() {
                return Err(format!(
                    "Патч ожидает каталог {}, но по этому пути уже существует файл",
                    out.display()
                ));
            }
            if !out.exists() {
                let base = nearest_existing_dir(out.parent().unwrap_or(target))
                    .ok_or_else(|| format!("Не найден существующий родительский каталог для {}", out.display()))?;
                if checked_dirs.insert(base.clone()) {
                    directory_probes += 1;
                    check_directory_writable(&base, directory_probes)?;
                }
            }
            continue;
        }

        if out.exists() {
            if !out.is_file() {
                return Err(format!(
                    "Патч ожидает файл {}, но по этому пути находится не файл",
                    out.display()
                ));
            }
            existing_files += 1;
            check_existing_file_writable(&out, logger)?;
        } else {
            let parent = out.parent().unwrap_or(target);
            let base = nearest_existing_dir(parent)
                .ok_or_else(|| format!("Не найден существующий родительский каталог для {}", out.display()))?;
            if checked_dirs.insert(base.clone()) {
                directory_probes += 1;
                check_directory_writable(&base, directory_probes)?;
            }
        }
    }

    logger.info(format!(
        "Проверка доступа: OK (существующих файлов патча: {}, проверок каталогов: {})",
        existing_files, directory_probes
    ));
    Ok(())
}

fn create_patch_file(path: &Path, logger: &Arc<Logger>) -> Result<File, String> {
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
text = replace_once(text, old_access, new_access, "patch-scoped access check")

text = replace_once(
    text,
    '            let mut dst = File::create(&out).map_err(|e| format!("{}: {}", out.display(), e))?;\n            io::copy(&mut entry, &mut dst).map_err(|e| format!("{}: {}", out.display(), e))?;',
    '            let mut dst = create_patch_file(&out, logger)?;\n            io::copy(&mut entry, &mut dst).map_err(|e| format!("Ошибка записи {}: {}{}", out.display(), e, lock_suffix(&out)))?;',
    "extract create with diagnostics",
)

# Add regression tests to zip_util.
if "patch_destination_list_does_not_scan_target_tree" not in text:
    text += r'''

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn patch_destination_list_does_not_scan_target_tree() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("jpatch2-zip-test-{}-{}", std::process::id(), stamp));
        fs::create_dir_all(&root).unwrap();
        let zip_path = root.join("patch.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opt = FileOptions::default().compression_method(CompressionMethod::Stored);
            zip.add_directory("BIN/", opt).unwrap();
            zip.start_file("BIN/only-this-file.dll", opt).unwrap();
            zip.write_all(b"test").unwrap();
            zip.finish().unwrap();
        }
        let entries = patch_destinations(&zip_path).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|e| e.relative == PathBuf::from("BIN").join("only-this-file.dll")));
        fs::remove_dir_all(&root).unwrap();
    }
}
'''
path.write_text(text, encoding="utf-8")


# --- windows_util.rs: Restart Manager diagnostics for file locks.
path = ROOT / "src" / "windows_util.rs"
text = path.read_text(encoding="utf-8")
rm_code = r'''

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
        let register = RmRegisterResources(
            session,
            1,
            file_ptrs.as_ptr(),
            0,
            null_mut(),
            0,
            null_mut(),
        );
        if register != 0 {
            let _ = RmEndSession(session);
            return None;
        }

        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reasons = 0u32;
        let first = RmGetList(
            session,
            &mut needed,
            &mut count,
            null_mut(),
            &mut reasons,
        );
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
'''
text = replace_once(text, "\n#[cfg(test)]\nmod tests {", rm_code + "\n\n#[cfg(test)]\nmod tests {", "Restart Manager insertion")
path.write_text(text, encoding="utf-8")


# --- updater.rs: call patch-scoped preflight.
path = ROOT / "src" / "updater.rs"
text = path.read_text(encoding="utf-8")
text = replace_once(
    text,
    "        zip_util::check_rw_access(&target, logger)?;",
    "        zip_util::check_patch_write_access(patch, &target, logger)?;",
    "updater access call",
)
path.write_text(text, encoding="utf-8")


# --- version metadata.
path = ROOT / "Cargo.toml"
text = path.read_text(encoding="utf-8")
text = replace_once(text, 'version = "2.4.0"', 'version = "2.4.1"', "Cargo version")
path.write_text(text, encoding="utf-8")

path = ROOT / "build.rs"
text = path.read_text(encoding="utf-8")
text = text.replace("2.4.0.0", "2.4.1.0")
path.write_text(text, encoding="utf-8")


# --- README.
path = ROOT / "README.md"
text = path.read_text(encoding="utf-8")
text = replace_once(text, "Текущая версия: **2.4.0**.", "Текущая версия: **2.4.1**.", "README version")
text = replace_once(
    text,
    "6. проверяет доступ к файлам;",
    "6. проверяет возможность записи только для файлов и каталогов, которые реально входят в ZIP-патч; существующие read-only файлы патча переводятся в режим записи;",
    "README sequence access",
)
needle = "На время распаковки патча включается process guard с проверкой примерно каждые 250 мс. Если пользователь или планировщик повторно запускает процесс из обновляемой папки, JPatch2 завершает его; если обнаруживается связанный `chp.exe`, завершается его дерево. Guard отключается после окончания установки и обновления `LAST_UPDATE`.\n"
addition = needle + "\nПеред распаковкой JPatch2 больше не пытается открыть на запись каждый файл существующего `BIN / PROJECT / config`. Проверяются только назначения из выбранного ZIP-патча. Если целевой файл имеет атрибут read-only, атрибут снимается после успешного backup. При ошибке блокировки JPatch2 использует Windows Restart Manager и по возможности выводит имя процесса, PID и Session ID, удерживающие файл.\n"
text = replace_once(text, needle, addition, "README patch access diagnostics")
path.write_text(text, encoding="utf-8")


# --- CHANGELOG.
path = ROOT / "CHANGELOG.md"
text = path.read_text(encoding="utf-8")
entry = '''## 2.4.1 — 2026-10-14\n\n### Проверка доступа к файлам\n\n- Исправлена слишком широкая preflight-проверка 2.4.0: JPatch2 больше не требует доступ на запись ко всем существующим файлам `BIN / PROJECT / config`.\n- Перед установкой проверяются только файлы и каталоги, которые реально присутствуют в выбранном ZIP-патче. Посторонний или неизменяемый файл больше не может остановить обновление.\n- Для существующих файлов патча автоматически снимается атрибут read-only после создания и проверки backup.\n- Проверка блокировок и открытие целевого файла повторяются несколько раз, чтобы переживать кратковременные блокировки.\n- При постоянной блокировке используется Windows Restart Manager: в сообщение об ошибке по возможности добавляются имя приложения, PID и Session ID процесса, удерживающего файл.\n- Аналогичная диагностика добавлена на этап фактической распаковки на случай блокировки, возникшей уже после preflight-проверки.\n\n'''
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
if "## 2.4.1" not in text:
    text = replace_once(text, marker, marker + entry, "CHANGELOG 2.4.1")
path.write_text(text, encoding="utf-8")

print("JPatch2 2.4.1 patch applied")
