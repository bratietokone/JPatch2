// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("JPatch2 собирается только для Windows");

mod gui;
mod ini;
mod logging;
mod services;
mod updater;
mod windows_util;
mod zip_util;

use logging::{LogSink, Logger};
use std::ffi::OsStr;
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Arc;
use updater::InstallOptions;
use winapi::um::fileapi::{CreateFileW, OPEN_EXISTING};
use winapi::um::handleapi::INVALID_HANDLE_VALUE;
use winapi::um::processenv::SetStdHandle;
use winapi::um::winbase::{STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use winapi::um::wincon::{AttachConsole, SetConsoleCP, SetConsoleOutputCP, ATTACH_PARENT_PROCESS};
use winapi::um::winnt::{FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE};

const CP_UTF8: u32 = 65001;

fn w(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn attach_console() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);

        let out = CreateFileW(
            w("CONOUT$").as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if out != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_OUTPUT_HANDLE, out);
            SetStdHandle(STD_ERROR_HANDLE, out);
        }

        let input = CreateFileW(
            w("CONIN$").as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
        if input != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_INPUT_HANDLE, input);
        }

        SetConsoleOutputCP(CP_UTF8);
        SetConsoleCP(CP_UTF8);
    }
}

fn print_help() {
    println!(
        "JPatch2 {}\n\nИспользование:\n  JPatch2.exe --target <root> --patch <archive.zip> [--force] [--no-backup] [--delete-backups] [--y] [--silent]\n  JPatch2.exe --all --patch <archive.zip> [--force] [--no-backup] [--delete-backups] [--y] [--silent]\n  JPatch2.exe --target <root> --backup-only [--delete-backups] [--silent]\n  JPatch2.exe --all --backup-only [--delete-backups] [--y] [--silent]\n\nРазовый режим:\n  --target <root>       Каталог установки, внутри которого находится JUPITER (например C:\\JP). Также можно указать сам каталог JUPITER.\n\nМассовый режим:\n  --all                 Найти все установки Jupiter и обработать их последовательно.\n\nРежимы и параметры:\n  --patch <zip>         ZIP-архив обновления. Не требуется при --backup-only.\n  --backup-only         Только создать и проверить резервную копию, без установки патча.\n  --no-backup           Установить патч без создания резервной копии. Требует подтверждения, если не указан --y.\n  --delete-backups      После успешной проверки нового backup удалить предыдущие backup JPatch2. Нельзя использовать с --no-backup.\n  --force               Разрешить принудительную установку. В режиме --backup-only не используется.\n  --y                   Автоматически подтвердить массовую операцию или предупреждение --no-backup.\n  --silent              Не ожидать нажатия клавиши перед завершением CLI.\n  --help, -h, /?        Показать эту справку.\n\nБез параметров запускается GUI.\n\nПо умолчанию backup перед установкой обязателен. Режим --no-backup включается только явно и не отключает проверки патча, остановку процессов или process guard.",
        env!("CARGO_PKG_VERSION")
    );
}

#[derive(Debug)]
enum CliMode {
    Single {
        options: InstallOptions,
        assume_yes: bool,
    },
    Batch {
        patch: Option<PathBuf>,
        force: bool,
        assume_yes: bool,
        backup_only: bool,
        no_backup: bool,
        delete_previous_backups: bool,
    },
}

#[derive(Debug)]
struct CliOptions {
    mode: CliMode,
    silent: bool,
}

fn parse_cli(args: &[String]) -> Result<CliOptions, String> {
    let mut target = None;
    let mut patch = None;
    let mut force = false;
    let mut all = false;
    let mut assume_yes = false;
    let mut silent = false;
    let mut backup_only = false;
    let mut no_backup = false;
    let mut delete_previous_backups = false;
    let mut i = 0usize;

    while i < args.len() {
        match args[i].as_str() {
            "--target" => {
                i += 1;
                target = args.get(i).map(PathBuf::from);
                if target.is_none() {
                    return Err("После --target требуется путь".into());
                }
            }
            "--patch" => {
                i += 1;
                patch = args.get(i).map(PathBuf::from);
                if patch.is_none() {
                    return Err("После --patch требуется путь".into());
                }
            }
            "--force" => force = true,
            "--all" => all = true,
            "--y" => assume_yes = true,
            "--silent" => silent = true,
            "--backup-only" => backup_only = true,
            "--no-backup" => no_backup = true,
            "--delete-backups" => delete_previous_backups = true,
            "--help" | "-h" | "/?" => return Err("__HELP__".into()),
            x => return Err(format!("Неизвестный параметр: {}", x)),
        }
        i += 1;
    }

    if backup_only && no_backup {
        return Err(
            "Параметры --backup-only и --no-backup нельзя использовать одновременно".into(),
        );
    }
    if no_backup && delete_previous_backups {
        return Err(
            "Параметры --no-backup и --delete-backups нельзя использовать одновременно".into(),
        );
    }
    if backup_only && patch.is_some() {
        return Err("В режиме --backup-only параметр --patch не требуется. Уберите --patch или отключите --backup-only".into());
    }
    if backup_only && force {
        return Err("Параметр --force не используется вместе с --backup-only".into());
    }
    if !backup_only && patch.is_none() {
        return Err("Не указан --patch (или используйте --backup-only)".into());
    }

    let mode = if all {
        if target.is_some() {
            return Err("Параметры --all и --target нельзя использовать одновременно".into());
        }
        CliMode::Batch {
            patch,
            force,
            assume_yes,
            backup_only,
            no_backup,
            delete_previous_backups,
        }
    } else {
        if assume_yes && !no_backup {
            return Err("В разовом режиме --y используется только вместе с --no-backup".into());
        }
        CliMode::Single {
            options: InstallOptions {
                target: target.ok_or_else(|| {
                    "Не указан --target (или используйте --all для массового режима)".to_string()
                })?,
                patch,
                force,
                backup_only,
                no_backup,
                delete_previous_backups,
            },
            assume_yes,
        }
    };

    Ok(CliOptions { mode, silent })
}

fn confirm_batch(
    backup_only: bool,
    no_backup: bool,
    delete_previous_backups: bool,
    installation_count: usize,
) -> bool {
    let action = if backup_only {
        "массовое создание резервных копий"
    } else {
        "массовое обновление"
    };
    println!("\nОперация: {}", action);
    if no_backup {
        println!(
            "ВНИМАНИЕ: без резервной копии будут обновлены установок: {}.",
            installation_count
        );
        println!("В случае ошибки автоматическое восстановление исходных файлов будет невозможно.");
    } else if delete_previous_backups {
        println!("После успешной проверки нового backup предыдущие backup JPatch2 будут удалены.");
    }
    print!("Запустить операцию для найденных установок? [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn confirm_no_backup_single() -> bool {
    println!("\nВНИМАНИЕ: обновление будет выполнено без резервной копии.");
    println!("В случае ошибки автоматическое восстановление исходных файлов будет невозможно.");
    print!("Продолжить установку без резервной копии? [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn confirm_retry(error: &str, backup_verified: bool, no_backup: bool) -> bool {
    eprintln!("\nОшибка установки: {}", error);
    if no_backup {
        println!(
            "Установка выполняется без backup. При повторе резервная копия создаваться не будет."
        );
    } else if backup_verified {
        println!(
            "Резервная копия уже успешно проверена. При повторе новый backup создаваться не будет."
        );
    } else {
        println!("Резервная копия ещё не была успешно проверена. При повторе backup будет создан заново.");
    }
    print!("Повторить попытку установки? [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

fn pause_before_exit() {
    println!("\nДля закрытия нажмите любую клавишу...");
    let _ = io::stdout().flush();
    let _ = std::process::Command::new("cmd.exe")
        .args(["/C", "pause >nul"])
        .status();
}

fn make_logger() -> Arc<Logger> {
    let sink: LogSink = Arc::new(|line| println!("{}", line));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
    let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    let logger = Logger::new(exe_dir, Some(sink));
    if let Some(warn) = logger.init_warning() {
        logger.warn(warn);
    }
    logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
    logger.info("Режим: CLI");
    logger.info(format!("Лог запуска: {}", logger.path().display()));
    logger.info(format!("Последний лог: {}", logger.latest_path().display()));
    logger
}

fn run_single_cli(opt: &InstallOptions, assume_yes: bool, logger: &Arc<Logger>) -> i32 {
    if opt.no_backup && !assume_yes && !confirm_no_backup_single() {
        logger.info("Установка без backup отменена пользователем до запуска");
        println!("Операция отменена.");
        return 0;
    }
    let result = if opt.backup_only {
        updater::run_update(opt, logger)
    } else {
        updater::run_update_with_retry(opt, logger, |error, backup_verified| {
            confirm_retry(error, backup_verified, opt.no_backup)
        })
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            logger.error(&e);
            eprintln!("Ошибка: {}", e);
            10
        }
    }
}

fn run_batch_cli(
    patch: Option<PathBuf>,
    force: bool,
    assume_yes: bool,
    backup_only: bool,
    no_backup: bool,
    delete_previous_backups: bool,
    logger: &Arc<Logger>,
) -> i32 {
    let installations = updater::find_jupiter_installations();
    if installations.is_empty() {
        let msg = "Не найдено ни одной поддерживаемой установки Jupiter";
        logger.error(msg);
        eprintln!("Ошибка: {}", msg);
        return 10;
    }

    println!("Найдено установок Jupiter: {}", installations.len());
    for (index, target) in installations.iter().enumerate() {
        println!("  {}. {}", index + 1, target.display());
    }

    logger.info(format!(
        "Массовый режим: найдено установок {}",
        installations.len()
    ));
    logger.info(format!(
        "Операция: {}",
        if backup_only {
            "только резервная копия"
        } else {
            "обновление"
        }
    ));
    logger.info(format!(
        "Backup перед обновлением: {}",
        if no_backup && !backup_only {
            "OFF"
        } else {
            "ON"
        }
    ));
    logger.info(format!(
        "Удаление предыдущих backup: {}",
        if delete_previous_backups { "ON" } else { "OFF" }
    ));
    for target in &installations {
        logger.info(format!("Найдена установка: {}", target.display()));
    }

    if !assume_yes
        && !confirm_batch(
            backup_only,
            no_backup,
            delete_previous_backups,
            installations.len(),
        )
    {
        logger.info("Массовая операция отменена пользователем до запуска");
        println!("Операция отменена.");
        return 0;
    }

    let total = installations.len();
    let mut success = 0usize;
    let mut errors = 0usize;

    for (index, target) in installations.into_iter().enumerate() {
        let n = index + 1;
        logger.info(format!(
            "========== [{}/{}] {} ==========",
            n,
            total,
            target.display()
        ));
        println!("\n[{}/{}] {}", n, total, target.display());
        let opt = InstallOptions {
            target: target.clone(),
            patch: patch.clone(),
            force,
            backup_only,
            no_backup,
            delete_previous_backups,
        };
        let result = if backup_only {
            updater::run_update(&opt, logger)
        } else {
            updater::run_update_with_retry(&opt, logger, |error, backup_verified| {
                confirm_retry(error, backup_verified, no_backup)
            })
        };
        match result {
            Ok(()) => {
                success += 1;
                logger.success(format!("[{}/{}] {}: успешно", n, total, target.display()));
            }
            Err(error) => {
                errors += 1;
                logger.error(format!("[{}/{}] {}: {}", n, total, target.display(), error));
                eprintln!("[{}/{}] Ошибка: {}", n, total, error);
            }
        }
    }

    let operation = if backup_only {
        "Массовое резервное копирование"
    } else {
        "Массовое обновление"
    };
    let summary = if no_backup && !backup_only {
        format!(
            "{} завершено. Успешно: {}, ошибок: {}. Резервные копии: отключены",
            operation, success, errors
        )
    } else {
        format!(
            "{} завершено. Успешно: {}, ошибок: {}",
            operation, success, errors
        )
    };
    if errors == 0 {
        logger.success(&summary);
    } else {
        logger.warn(&summary);
    }
    println!("\n{}", summary);
    if errors == 0 {
        0
    } else {
        10
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(e) = gui::run() {
            unsafe {
                winapi::um::winuser::MessageBoxW(
                    null_mut(),
                    w(&e).as_ptr(),
                    w("JPatch2 - ошибка").as_ptr(),
                    winapi::um::winuser::MB_OK | winapi::um::winuser::MB_ICONERROR,
                );
            }
        }
        return;
    }

    attach_console();
    let cli = match parse_cli(&args) {
        Ok(v) => v,
        Err(e) if e == "__HELP__" => {
            print_help();
            return;
        }
        Err(e) => {
            eprintln!("Ошибка: {}", e);
            print_help();
            std::process::exit(2);
        }
    };

    let logger = make_logger();
    let exit_code = match cli.mode {
        CliMode::Single {
            options,
            assume_yes,
        } => run_single_cli(&options, assume_yes, &logger),
        CliMode::Batch {
            patch,
            force,
            assume_yes,
            backup_only,
            no_backup,
            delete_previous_backups,
        } => run_batch_cli(
            patch,
            force,
            assume_yes,
            backup_only,
            no_backup,
            delete_previous_backups,
            &logger,
        ),
    };

    if !cli.silent {
        pause_before_exit();
    }
    std::process::exit(exit_code);
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn single_no_backup_accepts_y() {
        let args = vec![
            "--target".to_string(),
            r"C:\JP".to_string(),
            "--patch".to_string(),
            r"D:\JUPITER 2026-10-14 12-00.zip".to_string(),
            "--no-backup".to_string(),
            "--y".to_string(),
        ];
        let parsed = parse_cli(&args).expect("no-backup CLI must parse");
        match parsed.mode {
            CliMode::Single {
                options,
                assume_yes,
            } => {
                assert!(options.no_backup);
                assert!(assume_yes);
            }
            _ => panic!("expected single mode"),
        }
    }

    #[test]
    fn no_backup_rejects_delete_backups() {
        let args = vec![
            "--target".to_string(),
            r"C:\JP".to_string(),
            "--patch".to_string(),
            r"D:\JUPITER 2026-10-14 12-00.zip".to_string(),
            "--no-backup".to_string(),
            "--delete-backups".to_string(),
        ];
        assert!(parse_cli(&args).is_err());
    }
}
