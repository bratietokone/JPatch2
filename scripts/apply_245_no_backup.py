from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(path: Path, old: str, new: str, label: str) -> None:
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:180]!r}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


# Version metadata.
replace_once(ROOT / "Cargo.toml", 'version = "2.4.4"', 'version = "2.4.5"', "Cargo.toml version")
replace_once(
    ROOT / "Cargo.lock",
    'name = "jpatch2"\nversion = "2.4.4"',
    'name = "jpatch2"\nversion = "2.4.5"',
    "Cargo.lock package version",
)
replace_once(ROOT / "build.rs", 'version="2.4.4.0"', 'version="2.4.5.0"', "manifest version")
replace_once(ROOT / "build.rs", 'res.set("FileVersion", "2.4.4.0");', 'res.set("FileVersion", "2.4.5.0");', "file version")
replace_once(ROOT / "build.rs", 'res.set("ProductVersion", "2.4.4.0");', 'res.set("ProductVersion", "2.4.5.0");', "product version")

# Core updater.
updater = ROOT / "src" / "updater.rs"
text = updater.read_text(encoding="utf-8")
text = text.replace(
    "    pub backup_only: bool,\n    pub delete_previous_backups: bool,",
    "    pub backup_only: bool,\n    pub no_backup: bool,\n    pub delete_previous_backups: bool,",
    1,
)
anchor = '''    logger.info(format!(
        "JPatch2 {}: начало операции",
        env!("CARGO_PKG_VERSION")
    ));
'''
insert = '''    if opt.backup_only && opt.no_backup {
        return Err("Режимы 'только backup' и 'установка без backup' нельзя использовать одновременно".to_string());
    }
    if opt.no_backup && opt.delete_previous_backups {
        return Err("Удаление предыдущих backup нельзя использовать при установке без backup".to_string());
    }

'''
if anchor not in text:
    raise RuntimeError("updater operation anchor not found")
text = text.replace(anchor, anchor + insert, 1)
old_mode = '''    logger.info(format!(
        "Режим: {}",
        if opt.backup_only {
            "только резервная копия"
        } else {
            "обновление"
        }
    ));
'''
new_mode = '''    logger.info(format!(
        "Режим: {}",
        if opt.backup_only {
            "только резервная копия"
        } else if opt.no_backup {
            "обновление без резервной копии"
        } else {
            "обновление"
        }
    ));
'''
if old_mode not in text:
    raise RuntimeError("updater mode log not found")
text = text.replace(old_mode, new_mode, 1)
old_backup_block = '''    if let Some(backup) = retry_state.verified_backup.as_ref() {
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
'''
new_backup_block = '''    if opt.no_backup {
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
'''
if old_backup_block not in text:
    raise RuntimeError("updater backup block not found")
text = text.replace(old_backup_block, new_backup_block, 1)
text = text.replace(
    '    logger.success("Обновление Jupiter завершено успешно");',
    '''    if opt.no_backup {
        logger.success("Обновление Jupiter завершено успешно. Резервная копия не создавалась");
    } else {
        logger.success("Обновление Jupiter завершено успешно");
    }''',
    1,
)
old_retry_log = '''                if backup_verified {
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
'''
new_retry_log = '''                if opt.no_backup {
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
'''
if old_retry_log not in text:
    raise RuntimeError("updater retry log block not found")
text = text.replace(old_retry_log, new_retry_log, 1)
updater.write_text(text, encoding="utf-8")

# CLI.
main = ROOT / "src" / "main.rs"
text = main.read_text(encoding="utf-8")
start = text.index("fn print_help() {")
end = text.index("\n#[derive(Debug)]\nenum CliMode", start)
new_help = r'''fn print_help() {
    println!(
        "JPatch2 {}\n\nИспользование:\n  JPatch2.exe --target <root> --patch <archive.zip> [--force] [--no-backup] [--delete-backups] [--y] [--silent]\n  JPatch2.exe --all --patch <archive.zip> [--force] [--no-backup] [--delete-backups] [--y] [--silent]\n  JPatch2.exe --target <root> --backup-only [--delete-backups] [--silent]\n  JPatch2.exe --all --backup-only [--delete-backups] [--y] [--silent]\n\nРазовый режим:\n  --target <root>       Каталог установки, внутри которого находится JUPITER (например C:\\JP). Также можно указать сам каталог JUPITER.\n\nМассовый режим:\n  --all                 Найти все установки Jupiter и обработать их последовательно.\n\nРежимы и параметры:\n  --patch <zip>         ZIP-архив обновления. Не требуется при --backup-only.\n  --backup-only         Только создать и проверить резервную копию, без установки патча.\n  --no-backup           Установить патч без создания резервной копии. Требует подтверждения, если не указан --y.\n  --delete-backups      После успешной проверки нового backup удалить предыдущие backup JPatch2. Нельзя использовать с --no-backup.\n  --force               Разрешить принудительную установку. В режиме --backup-only не используется.\n  --y                   Автоматически подтвердить массовую операцию или предупреждение --no-backup.\n  --silent              Не ожидать нажатия клавиши перед завершением CLI.\n  --help, -h, /?        Показать эту справку.\n\nБез параметров запускается GUI.\n\nПо умолчанию backup перед установкой обязателен. Режим --no-backup включается только явно и не отключает проверки патча, остановку процессов или process guard.",
        env!("CARGO_PKG_VERSION")
    );
}
'''
text = text[:start] + new_help + text[end:]
old_enum = '''enum CliMode {
    Single(InstallOptions),
    Batch {
        patch: Option<PathBuf>,
        force: bool,
        assume_yes: bool,
        backup_only: bool,
        delete_previous_backups: bool,
    },
}
'''
new_enum = '''enum CliMode {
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
'''
if old_enum not in text:
    raise RuntimeError("CliMode block not found")
text = text.replace(old_enum, new_enum, 1)
text = text.replace(
    "    let mut backup_only = false;\n    let mut delete_previous_backups = false;",
    "    let mut backup_only = false;\n    let mut no_backup = false;\n    let mut delete_previous_backups = false;",
    1,
)
text = text.replace(
    '            "--backup-only" => backup_only = true,\n            "--delete-backups" => delete_previous_backups = true,',
    '            "--backup-only" => backup_only = true,\n            "--no-backup" => no_backup = true,\n            "--delete-backups" => delete_previous_backups = true,',
    1,
)
old_rules = '''    if backup_only && patch.is_some() {
        return Err("В режиме --backup-only параметр --patch не требуется. Уберите --patch или отключите --backup-only".into());
    }
    if backup_only && force {
        return Err("Параметр --force не используется вместе с --backup-only".into());
    }
    if !backup_only && patch.is_none() {
        return Err("Не указан --patch (или используйте --backup-only)".into());
    }
'''
new_rules = '''    if backup_only && no_backup {
        return Err("Параметры --backup-only и --no-backup нельзя использовать одновременно".into());
    }
    if no_backup && delete_previous_backups {
        return Err("Параметры --no-backup и --delete-backups нельзя использовать одновременно".into());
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
'''
if old_rules not in text:
    raise RuntimeError("CLI validation rules not found")
text = text.replace(old_rules, new_rules, 1)
old_mode_build = '''    let mode = if all {
        if target.is_some() {
            return Err("Параметры --all и --target нельзя использовать одновременно".into());
        }
        CliMode::Batch {
            patch,
            force,
            assume_yes,
            backup_only,
            delete_previous_backups,
        }
    } else {
        if assume_yes {
            return Err("Параметр --y используется только вместе с --all".into());
        }
        CliMode::Single(InstallOptions {
            target: target.ok_or_else(|| {
                "Не указан --target (или используйте --all для массового режима)".to_string()
            })?,
            patch,
            force,
            backup_only,
            delete_previous_backups,
        })
    };
'''
new_mode_build = '''    let mode = if all {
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
'''
if old_mode_build not in text:
    raise RuntimeError("CLI mode construction not found")
text = text.replace(old_mode_build, new_mode_build, 1)
old_confirm_batch = '''fn confirm_batch(backup_only: bool, delete_previous_backups: bool) -> bool {
    let action = if backup_only {
        "массовое создание резервных копий"
    } else {
        "массовое обновление"
    };
    println!("\\nОперация: {}", action);
    if delete_previous_backups {
        println!("После успешной проверки нового backup предыдущие backup JPatch2 будут удалены.");
    }
    print!("Запустить операцию для найденных установок? [y/N]: ");
'''
new_confirm_batch = '''fn confirm_batch(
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
    println!("\\nОперация: {}", action);
    if no_backup {
        println!("ВНИМАНИЕ: без резервной копии будут обновлены установок: {}.", installation_count);
        println!("В случае ошибки автоматическое восстановление исходных файлов будет невозможно.");
    } else if delete_previous_backups {
        println!("После успешной проверки нового backup предыдущие backup JPatch2 будут удалены.");
    }
    print!("Запустить операцию для найденных установок? [y/N]: ");
'''
if old_confirm_batch not in text:
    raise RuntimeError("confirm_batch header not found")
text = text.replace(old_confirm_batch, new_confirm_batch, 1)
# Insert single no-backup confirmation before retry confirmation.
retry_anchor = "fn confirm_retry(error: &str, backup_verified: bool) -> bool {"
confirm_single = '''fn confirm_no_backup_single() -> bool {
    println!("\\nВНИМАНИЕ: обновление будет выполнено без резервной копии.");
    println!("В случае ошибки автоматическое восстановление исходных файлов будет невозможно.");
    print!("Продолжить установку без резервной копии? [y/N]: ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

'''
if retry_anchor not in text:
    raise RuntimeError("confirm_retry anchor not found")
text = text.replace(retry_anchor, confirm_single + retry_anchor, 1)
text = text.replace(
    "fn confirm_retry(error: &str, backup_verified: bool) -> bool {",
    "fn confirm_retry(error: &str, backup_verified: bool, no_backup: bool) -> bool {",
    1,
)
old_retry_note = '''    if backup_verified {
        println!(
            "Резервная копия уже успешно проверена. При повторе новый backup создаваться не будет."
        );
    } else {
        println!("Резервная копия ещё не была успешно проверена. При повторе backup будет создан заново.");
    }
'''
new_retry_note = '''    if no_backup {
        println!("Установка выполняется без backup. При повторе резервная копия создаваться не будет.");
    } else if backup_verified {
        println!(
            "Резервная копия уже успешно проверена. При повторе новый backup создаваться не будет."
        );
    } else {
        println!("Резервная копия ещё не была успешно проверена. При повторе backup будет создан заново.");
    }
'''
if old_retry_note not in text:
    raise RuntimeError("confirm_retry note not found")
text = text.replace(old_retry_note, new_retry_note, 1)
old_run_single = '''fn run_single_cli(opt: &InstallOptions, logger: &Arc<Logger>) -> i32 {
    let result = if opt.backup_only {
        updater::run_update(opt, logger)
    } else {
        updater::run_update_with_retry(opt, logger, confirm_retry)
    };
'''
new_run_single = '''fn run_single_cli(opt: &InstallOptions, assume_yes: bool, logger: &Arc<Logger>) -> i32 {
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
'''
if old_run_single not in text:
    raise RuntimeError("run_single_cli not found")
text = text.replace(old_run_single, new_run_single, 1)
text = text.replace(
    '''    backup_only: bool,
    delete_previous_backups: bool,
    logger: &Arc<Logger>,''',
    '''    backup_only: bool,
    no_backup: bool,
    delete_previous_backups: bool,
    logger: &Arc<Logger>,''',
    1,
)
text = text.replace(
    '''    logger.info(format!(
        "Удаление предыдущих backup: {}",
        if delete_previous_backups { "ON" } else { "OFF" }
    ));''',
    '''    logger.info(format!(
        "Backup перед обновлением: {}",
        if no_backup && !backup_only { "OFF" } else { "ON" }
    ));
    logger.info(format!(
        "Удаление предыдущих backup: {}",
        if delete_previous_backups { "ON" } else { "OFF" }
    ));''',
    1,
)
text = text.replace(
    "    if !assume_yes && !confirm_batch(backup_only, delete_previous_backups) {",
    "    if !assume_yes && !confirm_batch(backup_only, no_backup, delete_previous_backups, installations.len()) {",
    1,
)
text = text.replace(
    '''            force,
            backup_only,
            delete_previous_backups,
        };''',
    '''            force,
            backup_only,
            no_backup,
            delete_previous_backups,
        };''',
    1,
)
text = text.replace(
    "            updater::run_update_with_retry(&opt, logger, confirm_retry)",
    "            updater::run_update_with_retry(&opt, logger, |error, backup_verified| {\n                confirm_retry(error, backup_verified, no_backup)\n            })",
    1,
)
old_summary = '''    let summary = format!(
        "{} завершено. Успешно: {}, ошибок: {}",
        operation, success, errors
    );
'''
new_summary = '''    let summary = if no_backup && !backup_only {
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
'''
if old_summary not in text:
    raise RuntimeError("batch CLI summary not found")
text = text.replace(old_summary, new_summary, 1)
old_main_match = '''    let exit_code = match cli.mode {
        CliMode::Single(opt) => run_single_cli(&opt, &logger),
        CliMode::Batch {
            patch,
            force,
            assume_yes,
            backup_only,
            delete_previous_backups,
        } => run_batch_cli(
            patch,
            force,
            assume_yes,
            backup_only,
            delete_previous_backups,
            &logger,
        ),
    };
'''
new_main_match = '''    let exit_code = match cli.mode {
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
'''
if old_main_match not in text:
    raise RuntimeError("main CLI match not found")
text = text.replace(old_main_match, new_main_match, 1)
# Tests for parser.
text += r'''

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
            CliMode::Single { options, assume_yes } => {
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
'''
main.write_text(text, encoding="utf-8")

# GUI.
gui = ROOT / "src" / "gui_v4.rs"
text = gui.read_text(encoding="utf-8")
text = text.replace("const ID_DELETE_BACKUPS: usize = 1011;", "const ID_DELETE_BACKUPS: usize = 1011;\nconst ID_NO_BACKUP: usize = 1012;", 1)
text = text.replace("const ID_BATCH_DELETE_BACKUPS: usize = 1112;", "const ID_BATCH_DELETE_BACKUPS: usize = 1112;\nconst ID_BATCH_NO_BACKUP: usize = 1113;", 1)
text = text.replace("static mut DELETE_BACKUPS_CHECK: HWND = null_mut();", "static mut DELETE_BACKUPS_CHECK: HWND = null_mut();\nstatic mut NO_BACKUP_CHECK: HWND = null_mut();", 1)
text = text.replace("static mut BATCH_DELETE_BACKUPS_CHECK: HWND = null_mut();", "static mut BATCH_DELETE_BACKUPS_CHECK: HWND = null_mut();\nstatic mut BATCH_NO_BACKUP_CHECK: HWND = null_mut();", 1)
text = text.replace(
    '''unsafe fn delete_backups_checked() -> bool {
    SendMessageW(DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''',
    '''unsafe fn delete_backups_checked() -> bool {
    SendMessageW(DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn no_backup_checked() -> bool {
    SendMessageW(NO_BACKUP_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''',
    1,
)
text = text.replace(
    '''unsafe fn batch_delete_backups_checked() -> bool {
    SendMessageW(BATCH_DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''',
    '''unsafe fn batch_delete_backups_checked() -> bool {
    SendMessageW(BATCH_DELETE_BACKUPS_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
unsafe fn batch_no_backup_checked() -> bool {
    SendMessageW(BATCH_NO_BACKUP_CHECK, BM_GETCHECK, 0, 0) == BST_CHECKED as isize
}
''',
    1,
)
# Replace single refresh function wholesale.
start = text.index("unsafe fn refresh_action_state() {")
end = text.index("\nunsafe fn refresh_target()", start)
new_refresh = r'''unsafe fn refresh_action_state() {
    if UPDATING && ACTIVE_TAB == 0 {
        ACTION_STATE_KIND = 2;
        INSTALL_RESULT_KIND = 1;
        set_text(
            ACTION_STATUS,
            if backup_only_checked() {
                "Создание резервной копии…"
            } else {
                "Обновление выполняется…"
            },
        );
        EnableWindow(INSTALL_BUTTON, 0);
        redraw(INSTALL_BUTTON);
        return;
    }
    let backup_only = backup_only_checked();
    let no_backup = no_backup_checked();
    EnableWindow(PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(FORCE_HELP, if backup_only { 0 } else { 1 });
    EnableWindow(DELETE_BACKUPS_CHECK, if no_backup { 0 } else { 1 });
    set_text(
        INSTALL_BUTTON,
        if backup_only {
            "Создать резервную копию"
        } else {
            "Установить обновление"
        },
    );

    if backup_only {
        if TARGET_VALID {
            ACTION_STATE_KIND = 1;
            set_text(
                ACTION_STATUS,
                if delete_backups_checked() {
                    "Готово к backup. После проверки нового\r\nпредыдущие backup будут удалены."
                } else {
                    "Готово к созданию резервной копии"
                },
            );
            EnableWindow(INSTALL_BUTTON, 1);
        } else {
            ACTION_STATE_KIND = 0;
            set_text(
                ACTION_STATUS,
                "Выберите установку Jupiter\r\nдля резервного копирования.",
            );
            EnableWindow(INSTALL_BUTTON, 0);
        }
    } else if TARGET_VALID && PATCH_VALID {
        if !TARGET_LAST_UPDATE_VALID && !force_checked() {
            ACTION_STATE_KIND = 3;
            set_text(
                ACTION_STATUS,
                "Установленный патч не определён.\r\nВключите принудительную установку.",
            );
        } else if no_backup {
            ACTION_STATE_KIND = 3;
            set_text(ACTION_STATUS, "Готово к установке БЕЗ резервной копии");
        } else {
            ACTION_STATE_KIND = 1;
            set_text(ACTION_STATUS, "Готово к установке");
        }
        EnableWindow(INSTALL_BUTTON, 1);
    } else {
        ACTION_STATE_KIND = 0;
        set_text(ACTION_STATUS, "Выберите установку Jupiter\r\nи ZIP-патч.");
        EnableWindow(INSTALL_BUTTON, 0);
    }
    redraw(ACTION_STATUS);
    redraw(INSTALL_BUTTON);
}
'''
text = text[:start] + new_refresh + text[end:]
# Replace batch action state wholesale.
start = text.index("unsafe fn refresh_batch_action_state() {")
end = text.index("\nunsafe fn refresh_batch_installations()", start)
new_batch_refresh = r'''unsafe fn refresh_batch_action_state() {
    if UPDATING && ACTIVE_TAB == 1 {
        BATCH_ACTION_STATE_KIND = 2;
        BATCH_RESULT_KIND = 1;
        set_text(
            BATCH_ACTION_STATUS,
            if batch_backup_only_checked() {
                "Массовое резервное копирование выполняется…"
            } else {
                "Массовое обновление выполняется…"
            },
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
        redraw(BATCH_INSTALL_BUTTON);
        return;
    }
    let backup_only = batch_backup_only_checked();
    let no_backup = batch_no_backup_checked();
    EnableWindow(BATCH_PATCH_EDIT, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_PATCH_BROWSE, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_CHECK, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_FORCE_HELP, if backup_only { 0 } else { 1 });
    EnableWindow(BATCH_DELETE_BACKUPS_CHECK, if no_backup { 0 } else { 1 });
    set_text(
        BATCH_INSTALL_BUTTON,
        if backup_only {
            "Создать backup выбранных"
        } else {
            "Обновить выбранные"
        },
    );

    let total = batch_items().len();
    let selected = selected_batch_count();
    if total == 0 {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(
            BATCH_ACTION_STATUS,
            "Установки Jupiter не найдены.\r\nОбновите список.",
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if selected == 0 {
        BATCH_ACTION_STATE_KIND = 3;
        set_text(
            BATCH_ACTION_STATUS,
            &format!("Найдено: {}. Не выбрано ни одной установки.", total),
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else if backup_only {
        BATCH_ACTION_STATE_KIND = 1;
        let backup_status = if batch_delete_backups_checked() {
            format!("Готово к backup: {} из {}. Предыдущие\r\nbackup будут удалены после проверки новых.", selected, total)
        } else {
            format!(
                "Готово к backup. Выбрано установок: {} из {}.",
                selected, total
            )
        };
        set_text(BATCH_ACTION_STATUS, &backup_status);
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    } else if !BATCH_PATCH_VALID {
        BATCH_ACTION_STATE_KIND = 0;
        set_text(
            BATCH_ACTION_STATUS,
            &format!(
                "Выбрано установок: {} из {}.\r\nВыберите ZIP-патч.",
                selected, total
            ),
        );
        EnableWindow(BATCH_INSTALL_BUTTON, 0);
    } else {
        let needs_force = batch_items()
            .iter()
            .any(|item| item.selected && item.needs_force);
        if needs_force && !batch_force_checked() {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(
                BATCH_ACTION_STATUS,
                &format!(
                    "Выбрано: {} из {}. Для части установок\r\nнужна принудительная установка.",
                    selected, total
                ),
            );
        } else if no_backup {
            BATCH_ACTION_STATE_KIND = 3;
            set_text(
                BATCH_ACTION_STATUS,
                &format!("Готово БЕЗ backup. Выбрано: {} из {}.", selected, total),
            );
        } else {
            BATCH_ACTION_STATE_KIND = 1;
            set_text(
                BATCH_ACTION_STATUS,
                &format!("Готово. Выбрано установок: {} из {}.", selected, total),
            );
        }
        EnableWindow(BATCH_INSTALL_BUTTON, 1);
    }
    redraw(BATCH_ACTION_STATUS);
    redraw(BATCH_INSTALL_BUTTON);
}
'''
text = text[:start] + new_batch_refresh + text[end:]
# Working state controls.
text = text.replace("        DELETE_BACKUPS_CHECK,\n        CLEAR_LOG_BUTTON,", "        DELETE_BACKUPS_CHECK,\n        NO_BACKUP_CHECK,\n        CLEAR_LOG_BUTTON,", 1)
text = text.replace("        BATCH_DELETE_BACKUPS_CHECK,\n        CLEAR_LOG_BUTTON,", "        BATCH_DELETE_BACKUPS_CHECK,\n        BATCH_NO_BACKUP_CHECK,\n        CLEAR_LOG_BUTTON,", 1)
# Layout: add no-backup row and compact existing rows.
old_single_layout = '''    move_window(
        BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(73),
            w: action.w - s(36),
            h: s(24),
        },
    );
    move_window(
        DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(99),
            w: action.w - s(36),
            h: s(24),
        },
    );
    move_window(
        FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(126),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(27),
        },
    );
'''
new_single_layout = '''    move_window(
        BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(72),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        NO_BACKUP_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(96),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(120),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(145),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(25),
        },
    );
'''
if old_single_layout not in text:
    raise RuntimeError("single checkbox layout not found")
text = text.replace(old_single_layout, new_single_layout, 1)
text = text.replace("            y: action.y + s(124),\n            w: help_w,", "            y: action.y + s(143),\n            w: help_w,", 1)
text = text.replace("            y: action.y + s(124),\n            w: cli_w,", "            y: action.y + s(143),\n            w: cli_w,", 1)
text = text.replace("            y: action.y + s(160),\n            w: action.w - s(36),\n            h: s(48),", "            y: action.y + s(174),\n            w: action.w - s(36),\n            h: s(34),", 1)
old_batch_layout = '''    move_window(
        BATCH_BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(73),
            w: action.w - s(36),
            h: s(24),
        },
    );
    move_window(
        BATCH_DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(99),
            w: action.w - s(36),
            h: s(24),
        },
    );
    move_window(
        BATCH_FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(126),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(27),
        },
    );
'''
new_batch_layout = '''    move_window(
        BATCH_BACKUP_ONLY_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(72),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_NO_BACKUP_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(96),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_DELETE_BACKUPS_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(120),
            w: action.w - s(36),
            h: s(22),
        },
    );
    move_window(
        BATCH_FORCE_CHECK,
        RectI {
            x: force_x,
            y: action.y + s(145),
            w: (cli_x - s(8) - force_x).max(s(170)),
            h: s(25),
        },
    );
'''
if old_batch_layout not in text:
    raise RuntimeError("batch checkbox layout not found")
text = text.replace(old_batch_layout, new_batch_layout, 1)
# The second help/CLI/status occurrences belong to batch.
text = text.replace("            y: action.y + s(124),\n            w: help_w,", "            y: action.y + s(143),\n            w: help_w,", 1)
text = text.replace("            y: action.y + s(124),\n            w: cli_w,", "            y: action.y + s(143),\n            w: cli_w,", 1)
text = text.replace("            y: action.y + s(160),\n            w: action.w - s(36),\n            h: s(48),", "            y: action.y + s(174),\n            w: action.w - s(36),\n            h: s(34),", 1)
# Control arrays.
text = text.replace("unsafe fn single_controls() -> [HWND; 27] {", "unsafe fn single_controls() -> [HWND; 28] {", 1)
text = text.replace("        DELETE_BACKUPS_CHECK,\n        INSTALL_BUTTON,", "        DELETE_BACKUPS_CHECK,\n        NO_BACKUP_CHECK,\n        INSTALL_BUTTON,", 1)
text = text.replace("unsafe fn batch_controls() -> [HWND; 15] {", "unsafe fn batch_controls() -> [HWND; 16] {", 1)
text = text.replace("        BATCH_DELETE_BACKUPS_CHECK,\n        BATCH_INSTALL_BUTTON,", "        BATCH_DELETE_BACKUPS_CHECK,\n        BATCH_NO_BACKUP_CHECK,\n        BATCH_INSTALL_BUTTON,", 1)
# Create controls.
text = text.replace(
    '''    DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_DELETE_BACKUPS,
    );
''',
    '''    NO_BACKUP_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Установить без бэкапа",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_NO_BACKUP,
    );
    DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_DELETE_BACKUPS,
    );
''',
    1,
)
text = text.replace(
    '''    BATCH_DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_DELETE_BACKUPS,
    );
''',
    '''    BATCH_NO_BACKUP_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Установить без бэкапа",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_NO_BACKUP,
    );
    BATCH_DELETE_BACKUPS_CHECK = make_control_ex(
        0,
        "BUTTON",
        "Удалить предыдущие бэкапы",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX,
        hwnd,
        ID_BATCH_DELETE_BACKUPS,
    );
''',
    1,
)
# Button background list.
text = text.replace("                || control == DELETE_BACKUPS_CHECK\n                || control == BATCH_BACKUP_ONLY_CHECK", "                || control == DELETE_BACKUPS_CHECK\n                || control == NO_BACKUP_CHECK\n                || control == BATCH_BACKUP_ONLY_CHECK", 1)
text = text.replace("                || control == BATCH_DELETE_BACKUPS_CHECK", "                || control == BATCH_DELETE_BACKUPS_CHECK\n                || control == BATCH_NO_BACKUP_CHECK", 1)
# Dialog helpers and help text.
ask_anchor = "unsafe fn ask_install_retry(hwnd: HWND, error: &str, backup_verified: bool) -> bool {"
helpers = r'''unsafe fn confirm_no_backup(hwnd: HWND, installation_count: Option<usize>) -> bool {
    let message = match installation_count {
        Some(count) => format!(
            "Без резервной копии будут обновлены установок: {}.\n\nВ случае ошибки автоматическое восстановление исходных файлов будет невозможно.\n\nПродолжить установку без резервной копии?",
            count
        ),
        None => "Резервная копия создаваться не будет.\n\nВ случае ошибки автоматическое восстановление исходных файлов будет невозможно.\n\nПродолжить установку без резервной копии?".to_string(),
    };
    MessageBoxW(
        hwnd,
        w(&message).as_ptr(),
        w("JPatch2 — установка без backup").as_ptr(),
        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
    ) == IDYES
}

'''
if ask_anchor not in text:
    raise RuntimeError("GUI retry anchor not found")
text = text.replace(ask_anchor, helpers + "unsafe fn ask_install_retry(hwnd: HWND, error: &str, backup_verified: bool, no_backup: bool) -> bool {", 1)
text = text.replace(
    '''    let backup_note = if backup_verified {
        "Резервная копия уже создана и успешно проверена. При повторной попытке новый backup создаваться не будет."
    } else {
        "Резервная копия ещё не была успешно проверена. При повторной попытке этап создания backup будет выполнен заново."
    };
''',
    '''    let backup_note = if no_backup {
        "Установка выполняется без backup. При повторной попытке резервная копия создаваться не будет."
    } else if backup_verified {
        "Резервная копия уже создана и успешно проверена. При повторной попытке новый backup создаваться не будет."
    } else {
        "Резервная копия ещё не была успешно проверена. При повторной попытке этап создания backup будет выполнен заново."
    };
''',
    1,
)
text = text.replace(
    "Резервная копия и её обязательная проверка при принудительной установке не отключаются.\\n\\nВ командной строке этому режиму соответствует параметр --force.",
    "Сам параметр --force не отключает резервную копию. Установку без backup можно включить отдельно явной опцией «Установить без бэкапа» / --no-backup.\\n\\nВ командной строке этому режиму соответствует параметр --force.",
    1,
)
old_cli_help_text = '''Разовое обновление:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --patch \\\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\\"\\n\\nТолько backup:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --backup-only\\n\\nМассовый backup всех найденных Jupiter:\\nJPatch2.exe --all --backup-only\\n\\n--delete-backups удаляет предыдущие backup JPatch2 только после успешной проверки нового.\\n--y автоматически подтверждает массовую операцию.\\n--force включает принудительную установку патча.\\n--silent отключает финальное ожидание нажатия клавиши.'''
new_cli_help_text = '''Разовое обновление:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --patch \\\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\\"\\n\\nБез backup:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --patch \\\"D:\\\\Updates\\\\JUPITER 2026-10-12 12-00.zip\\\" --no-backup\\n\\nТолько backup:\\nJPatch2.exe --target \\\"C:\\\\JP\\\" --backup-only\\n\\nМассовый backup всех найденных Jupiter:\\nJPatch2.exe --all --backup-only\\n\\n--no-backup явно отключает создание резервной копии и требует подтверждения, если нет --y.\\n--delete-backups удаляет предыдущие backup JPatch2 только после успешной проверки нового и несовместим с --no-backup.\\n--y автоматически подтверждает массовую операцию или предупреждение --no-backup.\\n--force включает принудительную установку патча.\\n--silent отключает финальное ожидание нажатия клавиши.'''
if old_cli_help_text not in text:
    raise RuntimeError("GUI CLI help text not found")
text = text.replace(old_cli_help_text, new_cli_help_text, 1)
# WM_COMMAND single toggles.
text = text.replace(
    '''                ID_BACKUP_ONLY => {
                    reset_install_result();
                    if backup_only_checked() {
                        SendMessageW(FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    refresh_action_state();
                }
''',
    '''                ID_BACKUP_ONLY => {
                    reset_install_result();
                    if backup_only_checked() {
                        SendMessageW(FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(NO_BACKUP_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    refresh_action_state();
                }
                ID_NO_BACKUP => {
                    reset_install_result();
                    if no_backup_checked() {
                        SendMessageW(BACKUP_ONLY_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(DELETE_BACKUPS_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    refresh_action_state();
                }
''',
    1,
)
# Single install: capture and confirm no_backup.
text = text.replace(
    '''                    let force = !backup_only && force_checked();
                    let delete_previous_backups = delete_backups_checked();
                    clear_log();''',
    '''                    let force = !backup_only && force_checked();
                    let no_backup = !backup_only && no_backup_checked();
                    let delete_previous_backups = !no_backup && delete_backups_checked();
                    if no_backup && !confirm_no_backup(hwnd, None) {
                        return 0;
                    }
                    clear_log();''',
    1,
)
text = text.replace(
    '''                            force,
                            backup_only,
                            delete_previous_backups,
                        };''',
    '''                            force,
                            backup_only,
                            no_backup,
                            delete_previous_backups,
                        };''',
    1,
)
text = text.replace(
    "                                    ask_install_retry(hwnd, error, backup_verified)",
    "                                    ask_install_retry(hwnd, error, backup_verified, no_backup)",
    1,
)
text = text.replace(
    '''                                } else {
                                    "Обновление Jupiter завершено успешно".to_string()
                                },''',
    '''                                } else if no_backup {
                                    "Обновление Jupiter завершено успешно. Резервная копия не создавалась."
                                        .to_string()
                                } else {
                                    "Обновление Jupiter завершено успешно".to_string()
                                },''',
    1,
)
# Batch toggles.
text = text.replace(
    '''                ID_BATCH_BACKUP_ONLY => {
                    reset_batch_result();
                    if batch_backup_only_checked() {
                        SendMessageW(BATCH_FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    render_batch_list();
                    refresh_batch_action_state();
                }
''',
    '''                ID_BATCH_BACKUP_ONLY => {
                    reset_batch_result();
                    if batch_backup_only_checked() {
                        SendMessageW(BATCH_FORCE_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(BATCH_NO_BACKUP_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    render_batch_list();
                    refresh_batch_action_state();
                }
                ID_BATCH_NO_BACKUP => {
                    reset_batch_result();
                    if batch_no_backup_checked() {
                        SendMessageW(BATCH_BACKUP_ONLY_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                        SendMessageW(BATCH_DELETE_BACKUPS_CHECK, BM_SETCHECK, BST_UNCHECKED as WPARAM, 0);
                    }
                    render_batch_list();
                    refresh_batch_action_state();
                }
''',
    1,
)
# Batch install capture no_backup after selection exists, confirm with count.
text = text.replace(
    '''                    let patch = if backup_only {
                        None
                    } else {
                        Some(PathBuf::from(text(BATCH_PATCH_EDIT).trim()))
                    };
                    let force = !backup_only && batch_force_checked();
                    let delete_previous_backups = batch_delete_backups_checked();
''',
    '''                    let patch = if backup_only {
                        None
                    } else {
                        Some(PathBuf::from(text(BATCH_PATCH_EDIT).trim()))
                    };
                    let force = !backup_only && batch_force_checked();
                    let no_backup = !backup_only && batch_no_backup_checked();
                    let delete_previous_backups = !no_backup && batch_delete_backups_checked();
                    if no_backup && !confirm_no_backup(hwnd, Some(selected.len())) {
                        return 0;
                    }
''',
    1,
)
text = text.replace(
    '''                                force,
                                backup_only,
                                delete_previous_backups,
                            };''',
    '''                                force,
                                backup_only,
                                no_backup,
                                delete_previous_backups,
                            };''',
    1,
)
text = text.replace(
    "                                        ask_install_retry(hwnd, error, backup_verified)",
    "                                        ask_install_retry(hwnd, error, backup_verified, no_backup)",
    1,
)
old_gui_summary = '''                        let summary = format!(
                            "{} завершено. Успешно: {}, ошибок: {}",
                            operation, success, errors
                        );
'''
new_gui_summary = '''                        let summary = if no_backup && !backup_only {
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
'''
if old_gui_summary not in text:
    raise RuntimeError("GUI batch summary not found")
text = text.replace(old_gui_summary, new_gui_summary, 1)
# Success status for single no backup.
text = text.replace(
    '''                    if backup_only {
                        "Резервная копия создана успешно"
                    } else {
                        "Обновление установлено успешно"
                    },''',
    '''                    if backup_only {
                        "Резервная копия создана успешно"
                    } else if no_backup_checked() {
                        "Обновление установлено без backup"
                    } else {
                        "Обновление установлено успешно"
                    },''',
    1,
)
gui.write_text(text, encoding="utf-8")

# README.
readme = ROOT / "README.md"
text = readme.read_text(encoding="utf-8")
text = text.replace("Текущая версия: **2.4.4**.", "Текущая версия: **2.4.5**.", 1)
text = text.replace(
    "- Поддерживается принудительная установка `--force` без отключения backup.",
    "- Поддерживается принудительная установка `--force`; отдельно можно явно выбрать установку без backup через GUI или `--no-backup`.",
    1,
)
text = text.replace(
    "При обычном запуске открывается вкладка **«Разовое обновление»**. На обеих вкладках доступны опции **«Только бэкап»** и **«Удалить предыдущие бэкапы»**.",
    "При обычном запуске открывается вкладка **«Разовое обновление»**. На обеих вкладках доступны опции **«Только бэкап»**, **«Установить без бэкапа»** и **«Удалить предыдущие бэкапы»**.",
    1,
)
needle = "Опция **«Удалить предыдущие бэкапы»** работает и при обновлении, и в режиме «Только бэкап». Старые архивы удаляются только после того, как новый backup создан и успешно проверен."
replacement = needle + "\n\nОпция **«Установить без бэкапа»** отключает создание резервной копии только для текущего запуска. Она взаимоисключается с «Только бэкап» и отключает «Удалить предыдущие бэкапы». Перед началом JPatch2 обязательно показывает отдельное предупреждение; настройка не сохраняется между запусками программы."
if needle not in text:
    raise RuntimeError("README GUI backup paragraph not found")
text = text.replace(needle, replacement, 1)
# Add no-backup section before backup-only section.
marker = "## Режим «Только бэкап»\n"
section = '''## Установка без резервной копии\n\nПо умолчанию JPatch2 всегда создаёт и полностью проверяет backup перед остановкой процессов и распаковкой патча. Этот безопасный режим остаётся стандартным.\n\nЕсли администратор явно включает **«Установить без бэкапа»** или передаёт `--no-backup`, этап создания и проверки резервной копии пропускается. Все остальные проверки сохраняются: структура Jupiter и `LAST_UPDATE`, проверка ZIP-патча, адресная остановка процессов, Restart Manager fallback, process guard, проверка доступа к файлам патча, распаковка и обновление `LAST_UPDATE`.\n\nПеред установкой без backup GUI показывает предупреждение. В массовом режиме указывается количество выбранных установок. CLI также требует подтверждения; `--y` подтверждает это предупреждение. `--no-backup` нельзя сочетать с `--backup-only` или `--delete-backups`.\n\nЕсли установка без backup завершается ошибкой и пользователь выбирает повтор, повторная попытка также выполняется без backup. JPatch2 не создаёт резервную копию поверх потенциально частично обновлённого состояния.\n\n'''
if marker not in text:
    raise RuntimeError("README backup-only marker not found")
text = text.replace(marker, section + marker, 1)
# CLI examples.
cli_marker = '''### Разовое обновление\n\n```powershell\nJPatch2.exe --target "C:\\JP" --patch "D:\\Updates\\JUPITER 2026-10-12 12-00.zip"\n```\n'''
cli_extra = cli_marker + '''\nБез резервной копии:\n\n```powershell\nJPatch2.exe --target "C:\\JP" --patch "D:\\Updates\\JUPITER 2026-10-12 12-00.zip" --no-backup\n```\n\nДля неинтерактивного подтверждения предупреждения:\n\n```powershell\nJPatch2.exe --target "C:\\JP" --patch "D:\\Updates\\JUPITER 2026-10-12 12-00.zip" --no-backup --y --silent\n```\n'''
if cli_marker not in text:
    raise RuntimeError("README CLI single marker not found")
text = text.replace(cli_marker, cli_extra, 1)
readme.write_text(text, encoding="utf-8")

# CHANGELOG.
changelog = ROOT / "CHANGELOG.md"
text = changelog.read_text(encoding="utf-8")
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
section = '''## 2.4.5 — 2026-10-14\n\n### Установка без резервной копии\n\n- Добавлена явная опция **«Установить без бэкапа»** в разовом и массовом GUI. По умолчанию backup по-прежнему обязателен.\n- Режим без backup взаимоисключается с «Только бэкап» и автоматически отключает «Удалить предыдущие бэкапы».\n- Перед запуском без backup GUI показывает отдельное предупреждение; в массовом режиме указывается количество выбранных установок.\n- Добавлен CLI-параметр `--no-backup`. Без `--y` он требует интерактивного подтверждения; в разовом CLI `--y` разрешён именно для подтверждения `--no-backup`.\n- `--no-backup` нельзя сочетать с `--backup-only` или `--delete-backups`.\n- При установке без backup сохраняются все остальные этапы защиты: проверка патча, адресная остановка процессов, Restart Manager fallback, process guard и проверка доступа к файлам патча.\n- Повтор после ошибки сохраняет режим без backup и не создаёт резервную копию поверх потенциально частично обновлённого состояния.\n- В логе и итоговых сообщениях явно указывается, что резервная копия не создавалась.\n\n'''
if marker not in text:
    raise RuntimeError("CHANGELOG marker not found")
text = text.replace(marker, marker + section, 1)
changelog.write_text(text, encoding="utf-8")
