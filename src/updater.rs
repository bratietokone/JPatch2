// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use crate::ini::{self, LastUpdate};
use crate::logging::Logger;
use crate::services;
use crate::windows_util;
use crate::zip_util;
use chrono::NaiveDateTime;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub target: PathBuf,
    pub patch: Option<PathBuf>,
    pub force: bool,
    pub backup_only: bool,
    pub no_backup: bool,
    pub delete_previous_backups: bool,
}

#[derive(Debug, Default)]
struct RetryState {
    verified_backup: Option<PathBuf>,
    originally_running_services: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct TargetInfo {
    pub target: PathBuf,
    pub domino_version: String,
    pub last_update: Option<NaiveDateTime>,
    pub last_update_error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PatchInfo {
    pub file_name: String,
    pub patch_datetime: NaiveDateTime,
    pub size: u64,
}

fn has_jupiter_structure(path: &Path) -> bool {
    ["BIN", "PROJECT", "config"]
        .iter()
        .all(|dir| path.join(dir).is_dir())
        && path.join("BIN").join("domino8.exe").is_file()
}

pub fn find_jupiter_installations() -> Vec<PathBuf> {
    fn push_candidate(path: PathBuf, found: &mut Vec<PathBuf>, seen: &mut HashSet<String>) {
        if !has_jupiter_structure(&path) {
            return;
        }
        let key = path.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            found.push(path);
        }
    }

    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for root in windows_util::fixed_drive_roots() {
        for candidate in [
            root.join("JUPITER"),
            root.join("JP").join("JUPITER"),
            root.join("JP_11.7").join("JUPITER"),
        ] {
            push_candidate(candidate, &mut found, &mut seen);
        }

        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if !file_type.is_dir() {
                    continue;
                }
                let dir = entry.path();
                let is_jupiter = dir
                    .file_name()
                    .and_then(|v| v.to_str())
                    .map(|v| v.eq_ignore_ascii_case("JUPITER"))
                    .unwrap_or(false);
                if is_jupiter {
                    push_candidate(dir.clone(), &mut found, &mut seen);
                }
                push_candidate(dir.join("JUPITER"), &mut found, &mut seen);
            }
        }
    }
    found.sort_by_key(|p| p.to_string_lossy().to_ascii_lowercase());
    found
}

pub fn resolve_target(selected: &Path) -> Result<PathBuf, String> {
    if has_jupiter_structure(selected) {
        return Ok(selected.to_path_buf());
    }

    let nested = selected.join("JUPITER");
    if has_jupiter_structure(&nested) {
        return Ok(nested);
    }

    Err("не найдена рабочая директория JUPITER. Выберите каталог установки (например C:\\JP), внутри которого находится папка JUPITER".to_string())
}

pub fn parse_patch_datetime(path: &Path) -> Result<NaiveDateTime, String> {
    let name = path.file_name().and_then(|x| x.to_str()).ok_or_else(|| {
        "имя архива обновления не является корректной Unicode-строкой".to_string()
    })?;
    let upper = name.to_uppercase();
    let marker = "JUPITER ";
    let pos = upper
        .find(marker)
        .ok_or_else(|| "имя патча должно содержать 'JUPITER YYYY-MM-DD HH-MM'".to_string())?;
    let start = pos + marker.len();
    let end = start + 16;
    if end > name.len() {
        return Err("имя патча должно содержать дату: JUPITER YYYY-MM-DD HH-MM".to_string());
    }
    NaiveDateTime::parse_from_str(&name[start..end], "%Y-%m-%d %H-%M").map_err(|_| {
        "не удалось определить дату патча из имени JUPITER YYYY-MM-DD HH-MM".to_string()
    })
}

pub fn inspect_target_info(selected: &Path) -> Result<TargetInfo, String> {
    let target = resolve_target(selected)?;
    let domino = target.join("BIN").join("domino8.exe");
    let domino_version =
        windows_util::file_version(&domino).unwrap_or_else(|_| "не определена".to_string());
    let run_ini = target.join("BIN").join("run.ini");
    let (last_update, last_update_error) = match ini::read_last_update(&run_ini) {
        LastUpdate::Valid(v) => (Some(v), None),
        LastUpdate::Missing(e) => (None, Some(e)),
    };
    Ok(TargetInfo {
        target,
        domino_version,
        last_update,
        last_update_error,
    })
}

pub fn inspect_target(selected: &Path) -> Result<String, String> {
    let info = inspect_target_info(selected)?;
    let lu = match info.last_update {
        Some(v) => v.format("%d.%m.%Y %H:%M:%S").to_string(),
        None => format!(
            "не определен ({})",
            info.last_update_error
                .unwrap_or_else(|| "неизвестная причина".into())
        ),
    };
    Ok(format!(
        "JUPITER: {} | Domino8: {} | LAST_UPDATE: {}",
        info.target.display(),
        info.domino_version,
        lu
    ))
}

pub fn inspect_patch_info(path: &Path) -> Result<PatchInfo, String> {
    if !path.is_file() {
        return Err(format!("файл не найден: {}", path.display()));
    }
    let patch_datetime = parse_patch_datetime(path)?;
    let file_name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| "имя файла не является корректной Unicode-строкой".to_string())?
        .to_string();
    let size = std::fs::metadata(path)
        .map_err(|e| format!("не удалось прочитать размер файла: {}", e))?
        .len();
    Ok(PatchInfo {
        file_name,
        patch_datetime,
        size,
    })
}

fn validate_target_structure(target: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info(format!("Рабочая директория JUPITER: {}", target.display()));
    for dir in ["BIN", "PROJECT", "config"] {
        let p = target.join(dir);
        if !p.is_dir() {
            return Err(format!("Не найден обязательный каталог {}", p.display()));
        }
        logger.info(format!("{}: OK", dir));
    }
    let domino = target.join("BIN").join("domino8.exe");
    if !domino.is_file() {
        return Err(format!("Не найден {}", domino.display()));
    }
    logger.info("BIN\\domino8.exe: OK");
    match windows_util::file_version(&domino) {
        Ok(v) => logger.info(format!("Domino8 version: {}", v)),
        Err(e) => logger.warn(e),
    }
    Ok(())
}

fn create_and_verify_backup_core(target: &Path, logger: &Arc<Logger>) -> Result<PathBuf, String> {
    let backup = zip_util::backup_path(target);
    zip_util::create_backup(target, &backup, logger)?;
    if let Err(e) = zip_util::verify_backup(&backup, logger) {
        logger.error(format!("Резервная копия не прошла проверку: {}", e));
        return Err(
            "Операция отменена: резервная копия не прошла обязательную проверку".to_string(),
        );
    }
    Ok(backup)
}

fn create_and_verify_backup(
    target: &Path,
    delete_previous: bool,
    logger: &Arc<Logger>,
) -> Result<PathBuf, String> {
    let backup = create_and_verify_backup_core(target, logger)?;
    if delete_previous {
        zip_util::delete_previous_backups(target, &backup, logger)?;
    }
    Ok(backup)
}

fn run_update_attempt(
    opt: &InstallOptions,
    logger: &Arc<Logger>,
    retry_state: &mut RetryState,
) -> Result<(), String> {
    logger.info(format!(
        "JPatch2 {}: начало операции",
        env!("CARGO_PKG_VERSION")
    ));
    if opt.backup_only && opt.no_backup {
        return Err(
            "Режимы 'только backup' и 'установка без backup' нельзя использовать одновременно"
                .to_string(),
        );
    }
    if opt.no_backup && opt.delete_previous_backups {
        return Err(
            "Удаление предыдущих backup нельзя использовать при установке без backup".to_string(),
        );
    }

    logger.info(format!(
        "Режим: {}",
        if opt.backup_only {
            "только резервная копия"
        } else if opt.no_backup {
            "обновление без резервной копии"
        } else {
            "обновление"
        }
    ));
    logger.info(format!(
        "Удаление предыдущих backup: {}",
        if opt.delete_previous_backups {
            "ON"
        } else {
            "OFF"
        }
    ));
    logger.info(format!(
        "Режим force: {}",
        if opt.force && !opt.backup_only {
            "ON"
        } else {
            "OFF"
        }
    ));
    logger.info(format!("Выбранная директория: {}", opt.target.display()));

    let target = resolve_target(&opt.target)?;
    if target != opt.target {
        logger.info(format!(
            "Автоматически найдена директория JUPITER: {}",
            target.display()
        ));
    }
    validate_target_structure(&target, logger)?;

    if opt.backup_only {
        logger.info("Режим только backup: процессы Jupiter не останавливаются; RDP/RemoteApp-сессии не затрагиваются");
        let backup = create_and_verify_backup(&target, opt.delete_previous_backups, logger)?;
        logger.success(format!(
            "Резервная копия Jupiter создана и проверена: {}",
            backup.display()
        ));
        return Ok(());
    }

    let run_ini = target.join("BIN").join("run.ini");
    logger.info("Чтение BIN\\run.ini / [common] LAST_UPDATE");
    let last = ini::read_last_update(&run_ini);
    let (installed, can_write_last_update) = match &last {
        LastUpdate::Valid(v) => {
            logger.info(format!("LAST_UPDATE: {}", v.format("%d/%m/%Y %H:%M:%S")));
            (Some(*v), true)
        }
        LastUpdate::Missing(reason) => {
            if !opt.force {
                return Err(format!(
                    "{}. Для принудительной установки используйте --force",
                    reason
                ));
            }
            logger.warn(reason);
            logger.warn("Использован --force: установка продолжится без редактирования run.ini");
            (None, false)
        }
    };

    let patch = opt
        .patch
        .as_ref()
        .ok_or_else(|| "Не указан архив обновления".to_string())?;
    if !patch.is_file() {
        return Err(format!("Архив обновления не найден: {}", patch.display()));
    }
    logger.info(format!("Архив обновления: {}", patch.display()));
    let patch_dt = parse_patch_datetime(patch)?;
    logger.info(format!(
        "Дата патча: {}",
        patch_dt.format("%d/%m/%Y %H:%M:%S")
    ));
    let count = zip_util::validate_patch(patch)?;
    logger.info(format!(
        "Проверка архива обновления: OK (записей: {})",
        count
    ));

    if let Some(installed) = installed {
        if patch_dt <= installed {
            if !opt.force {
                return Err(format!(
                    "Патч {} не новее LAST_UPDATE {}. Для принудительной установки используйте --force",
                    patch_dt.format("%d/%m/%Y %H:%M:%S"),
                    installed.format("%d/%m/%Y %H:%M:%S")
                ));
            }
            logger.warn("Выбранный патч не новее установленного; --force разрешает продолжить");
        }
    }

    if opt.no_backup {
        logger.warn("РЕЖИМ БЕЗ РЕЗЕРВНОЙ КОПИИ");
        logger.warn("Backup перед установкой патча отключён пользователем");
    } else if let Some(backup) = retry_state.verified_backup.as_ref() {
        logger.info(format!(
            "Повторная попытка: используется ранее созданная и проверенная резервная копия: {}",
            backup.display()
        ));
        logger.info("Создание нового backup пропущено");
    } else {
        logger.info("Создание и проверка резервной копии до остановки процессов Jupiter");
        let backup = create_and_verify_backup_core(&target, logger)?;
        retry_state.verified_backup = Some(backup.clone());
        if opt.delete_previous_backups {
            zip_util::delete_previous_backups(&target, &backup, logger)?;
        }
        logger.info("Резервная копия проверена. Подготовка к установке патча");
    }

    // Preserve service state across GUI/CLI retries. Stop Windows services
    // through SCM first, then only ordinary processes through the old logic.
    let mut stopped_services = services::StoppedServices::stop_for_update(
        &target, logger, &mut retry_state.originally_running_services,
    )?;
    let install_result = (|| -> Result<(), String> {
        windows_util::stop_jupiter_processes_for_target(&target, logger)?;
        let process_guard = windows_util::ProcessGuard::start(
            &target, stopped_services.monitored_names(), logger,
        )?;

        let result = (|| -> Result<(), String> {
            zip_util::check_patch_write_access(patch, &target, logger)?;
            zip_util::extract_patch(patch, &target, logger)?;

            if can_write_last_update {
                logger.info("Обновление LAST_UPDATE");
                ini::write_last_update(&run_ini, patch_dt)?;
                match ini::read_last_update(&run_ini) {
                    LastUpdate::Valid(v) if v == patch_dt => {
                        logger.info(format!("LAST_UPDATE = {}", v.format("%d/%m/%Y %H:%M:%S")))
                    }
                    _ => return Err("Не удалось подтвердить новое значение LAST_UPDATE".to_string()),
                }
            } else {
                logger.warn("LAST_UPDATE не изменялся (--force при отсутствующем/некорректном run.ini)");
            }
            Ok(())
        })();
        process_guard.stop();
        result
    })();

    // Always attempt restoration, including failed process-stop, guard start,
    // blocked files, extraction and run.ini write failures.
    let recovery = stopped_services.restore();
    match (install_result, recovery) {
        (Ok(()), Ok(())) => {}
        (Err(error), Ok(())) => return Err(error),
        (Ok(()), Err(error)) => return Err(error),
        (Err(error), Err(recovery_error)) => {
            return Err(format!("{}. {}", error, recovery_error));
        }
    }

    if opt.no_backup {
        logger.success("Обновление Jupiter завершено успешно. Резервная копия не создавалась");
    } else {
        logger.success("Обновление Jupiter завершено успешно");
    }
    Ok(())
}

pub fn run_update(opt: &InstallOptions, logger: &Arc<Logger>) -> Result<(), String> {
    let mut retry_state = RetryState::default();
    run_update_attempt(opt, logger, &mut retry_state)
}

pub fn run_update_with_retry<F>(
    opt: &InstallOptions,
    logger: &Arc<Logger>,
    mut ask_retry: F,
) -> Result<(), String>
where
    F: FnMut(&str, bool) -> bool,
{
    let mut retry_state = RetryState::default();
    let mut attempt = 1usize;
    loop {
        match run_update_attempt(opt, logger, &mut retry_state) {
            Ok(()) => return Ok(()),
            Err(error) => {
                if opt.backup_only {
                    return Err(error);
                }
                let backup_verified = retry_state.verified_backup.is_some();
                logger.error(format!(
                    "Попытка установки {} завершилась ошибкой: {}",
                    attempt, error
                ));
                if !ask_retry(&error, backup_verified) {
                    logger.info("Повторная попытка установки отклонена пользователем");
                    return Err(error);
                }
                attempt += 1;
                if opt.no_backup {
                    logger.warn(format!(
                        "Повторная попытка установки {}: режим без backup сохранён, резервная копия создаваться не будет",
                        attempt
                    ));
                } else if backup_verified {
                    logger.warn(format!(
                        "Повторная попытка установки {}: новый backup создаваться не будет, используется ранее проверенная резервная копия",
                        attempt
                    ));
                } else {
                    logger.warn(format!(
                        "Повторная попытка установки {}: backup ещё не был успешно проверен, этап резервного копирования будет выполнен заново",
                        attempt
                    ));
                }
            }
        }
    }
}
