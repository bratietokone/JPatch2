// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use crate::logging::Logger;
use crate::windows_util;
use chrono::{Duration, Local};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration as StdDuration;
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CP866: [char; 128] = [
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П', 'Р', 'С', 'Т',
    'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я', 'а', 'б', 'в', 'г', 'д', 'е',
    'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕',
    '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦',
    '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐',
    '▀', 'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я', 'Ё', 'ё',
    'Є', 'є', 'Ї', 'ї', 'Ў', 'ў', '°', '∙', '·', '√', '№', '¤', '■', ' ',
];

pub fn decode_zip_name(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    for &b in raw {
        if b < 0x80 {
            out.push(b as char);
        } else {
            out.push(CP866[(b - 0x80) as usize]);
        }
    }
    out
}

fn safe_relative(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    let p = Path::new(&normalized);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            _ => return Err(format!("Небезопасный путь внутри ZIP: {}", name)),
        }
    }
    if out.as_os_str().is_empty() {
        return Err("Пустое имя записи ZIP".to_string());
    }
    Ok(out)
}

pub fn validate_patch(path: &Path) -> Result<usize, String> {
    let f = File::open(path).map_err(|e| {
        format!(
            "Не удалось открыть архив обновления {}: {}",
            path.display(),
            e
        )
    })?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Архив обновления поврежден: {}", e))?;
    if zip.len() == 0 {
        return Err("Архив обновления пуст".to_string());
    }
    for i in 0..zip.len() {
        let file = zip
            .by_index(i)
            .map_err(|e| format!("Ошибка чтения ZIP: {}", e))?;
        let name = decode_zip_name(file.name_raw());
        let _ = safe_relative(&name)?;
    }
    Ok(zip.len())
}

#[derive(Clone, Debug)]
struct PatchDestination {
    relative: PathBuf,
    is_dir: bool,
}

fn patch_destinations(path: &Path) -> Result<Vec<PatchDestination>, String> {
    let f = File::open(path).map_err(|e| {
        format!(
            "Не удалось открыть архив обновления {}: {}",
            path.display(),
            e
        )
    })?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Архив обновления поврежден: {}", e))?;
    let mut result = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let entry = zip
            .by_index(i)
            .map_err(|e| format!("Ошибка чтения ZIP: {}", e))?;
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
        fs::set_permissions(path, permissions).map_err(|e| {
            format!(
                "Не удалось снять атрибут 'только чтение' с {}: {}",
                path.display(),
                e
            )
        })?;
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

fn try_open_existing_rw(path: &Path, attempts: usize) -> Result<(), io::Error> {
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

fn force_release_after_retries(
    path: &Path,
    error: &io::Error,
    logger: &Arc<Logger>,
) -> Result<bool, String> {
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
            fs::remove_file(&probe).map_err(|e| {
                format!(
                    "Не удалось удалить проверочный файл {}: {}",
                    probe.display(),
                    e
                )
            })?;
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
                let base =
                    nearest_existing_dir(out.parent().unwrap_or(target)).ok_or_else(|| {
                        format!(
                            "Не найден существующий родительский каталог для {}",
                            out.display()
                        )
                    })?;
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
            let base = nearest_existing_dir(parent).ok_or_else(|| {
                format!(
                    "Не найден существующий родительский каталог для {}",
                    out.display()
                )
            })?;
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

fn try_create_patch_file(path: &Path, attempts: usize) -> Result<File, io::Error> {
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

pub fn backup_path(target: &Path) -> PathBuf {
    let delete_after = (Local::now().date_naive() + Duration::days(14)).format("%Y-%m-%d");
    target.join(format!("Jupiter - удалить после {}.zip", delete_after))
}

fn is_jpatch_backup(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
        return false;
    };
    let lower = name.to_lowercase();
    lower.starts_with("jupiter - удалить после ") && lower.ends_with(".zip")
}

pub fn delete_previous_backups(
    target: &Path,
    keep: &Path,
    logger: &Arc<Logger>,
) -> Result<usize, String> {
    logger.info("Удаление предыдущих резервных копий JPatch2");
    let mut deleted = 0usize;
    for entry in fs::read_dir(target)
        .map_err(|e| format!("Не удалось прочитать каталог {}: {}", target.display(), e))?
    {
        let entry =
            entry.map_err(|e| format!("Ошибка чтения каталога {}: {}", target.display(), e))?;
        let path = entry.path();
        if path == keep || !is_jpatch_backup(&path) {
            continue;
        }
        fs::remove_file(&path).map_err(|e| {
            format!(
                "Не удалось удалить предыдущий backup {}: {}",
                path.display(),
                e
            )
        })?;
        deleted += 1;
        logger.info(format!("Удалён предыдущий backup: {}", path.display()));
    }
    logger.info(format!("Удалено предыдущих backup: {}", deleted));
    Ok(deleted)
}

pub fn create_backup(target: &Path, output: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info(format!("Создание резервной копии: {}", output.display()));
    if output.exists() {
        logger.warn("Архив резервной копии с таким именем уже существует и будет заменен");
        fs::remove_file(output).map_err(|e| format!("Не удалось заменить старый backup: {}", e))?;
    }

    let file = File::create(output)
        .map_err(|e| format!("Не удалось создать backup {}: {}", output.display(), e))?;
    let mut zip = ZipWriter::new(file);
    let opt = FileOptions::default().compression_method(CompressionMethod::Deflated);

    for root in ["BIN", "PROJECT", "config"] {
        add_tree(&mut zip, target, &target.join(root), opt)?;
    }
    zip.finish()
        .map_err(|e| format!("Ошибка завершения ZIP backup: {}", e))?;
    logger.info("Резервная копия создана");
    Ok(())
}

fn add_tree(
    zip: &mut ZipWriter<File>,
    base: &Path,
    path: &Path,
    opt: FileOptions,
) -> Result<(), String> {
    let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
    let name = rel.to_string_lossy().replace('\\', "/");
    if path.is_dir() {
        let dir_name = format!("{}/", name.trim_end_matches('/'));
        zip.add_directory(dir_name, opt)
            .map_err(|e| e.to_string())?;
        for entry in fs::read_dir(path).map_err(|e| format!("{}: {}", path.display(), e))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            add_tree(zip, base, &p, opt)?;
        }
    } else if path.is_file() {
        zip.start_file(name, opt).map_err(|e| e.to_string())?;
        let mut src = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        io::copy(&mut src, zip).map_err(|e| format!("{}: {}", path.display(), e))?;
    }
    Ok(())
}

pub fn verify_backup(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info("Проверка резервной копии");
    if !path.is_file() {
        return Err("Файл backup не создан".to_string());
    }
    let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len == 0 {
        return Err("Файл backup имеет нулевой размер".to_string());
    }

    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Backup ZIP не открывается: {}", e))?;
    let mut roots = [false; 3];
    for i in 0..zip.len() {
        let mut file = zip
            .by_index(i)
            .map_err(|e| format!("Ошибка чтения backup: {}", e))?;
        let name = decode_zip_name(file.name_raw()).replace('\\', "/");
        if name == "BIN/" || name.starts_with("BIN/") {
            roots[0] = true;
        }
        if name == "PROJECT/" || name.starts_with("PROJECT/") {
            roots[1] = true;
        }
        if name == "config/" || name.starts_with("config/") {
            roots[2] = true;
        }
        if !file.is_dir() {
            io::copy(&mut file, &mut io::sink())
                .map_err(|e| format!("Ошибка CRC/чтения {}: {}", name, e))?;
        }
    }
    if !roots[0] || !roots[1] || !roots[2] {
        return Err("Backup не содержит BIN / PROJECT / config".to_string());
    }
    logger.info(format!("Проверка backup: OK ({} байт)", len));
    Ok(())
}

pub fn extract_patch(path: &Path, target: &Path, logger: &Arc<Logger>) -> Result<usize, String> {
    logger.info("Распаковка обновления");
    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Не удалось открыть ZIP: {}", e))?;
    let mut extracted = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| format!("ZIP entry {}: {}", i, e))?;
        let decoded = decode_zip_name(entry.name_raw());
        let rel = safe_relative(&decoded)?;
        let out = target.join(rel);
        if entry.is_dir() || decoded.ends_with('/') || decoded.ends_with('\\') {
            fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
            }
            let mut dst = create_patch_file(&out, logger)?;
            io::copy(&mut entry, &mut dst).map_err(|e| {
                format!(
                    "Ошибка записи {}: {}{}",
                    out.display(),
                    e,
                    lock_suffix(&out)
                )
            })?;
            dst.flush().map_err(|e| e.to_string())?;
            extracted += 1;
        }
    }
    logger.info(format!("Распаковано файлов: {}", extracted));
    Ok(extracted)
}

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
        let root =
            std::env::temp_dir().join(format!("jpatch2-zip-test-{}-{}", std::process::id(), stamp));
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
        assert!(entries
            .iter()
            .any(|e| e.relative == PathBuf::from("BIN").join("only-this-file.dll")));
        fs::remove_dir_all(&root).unwrap();
    }
}
