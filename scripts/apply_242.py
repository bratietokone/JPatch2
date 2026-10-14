from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def replace_once(text: str, old: str, new: str, label: str) -> str:
    if old not in text:
        raise RuntimeError(f"pattern not found for {label}: {old[:180]!r}")
    return text.replace(old, new, 1)


# updater.rs: preserve a verified backup across retries within the current operation.
path = ROOT / "src" / "updater.rs"
text = path.read_text(encoding="utf-8")
text = replace_once(
    text,
    '''#[derive(Debug, Clone)]\npub struct InstallOptions {\n    pub target: PathBuf,\n    pub patch: Option<PathBuf>,\n    pub force: bool,\n    pub backup_only: bool,\n    pub delete_previous_backups: bool,\n}\n''',
    '''#[derive(Debug, Clone)]\npub struct InstallOptions {\n    pub target: PathBuf,\n    pub patch: Option<PathBuf>,\n    pub force: bool,\n    pub backup_only: bool,\n    pub delete_previous_backups: bool,\n}\n\n#[derive(Debug, Default)]\nstruct RetryState {\n    verified_backup: Option<PathBuf>,\n}\n''',
    "retry state",
)
text = replace_once(
    text,
    'pub fn run_update(opt: &InstallOptions, logger: &Arc<Logger>) -> Result<(), String> {',
    'fn run_update_attempt(\n    opt: &InstallOptions,\n    logger: &Arc<Logger>,\n    retry_state: &mut RetryState,\n) -> Result<(), String> {',
    "rename run_update to attempt",
)
text = replace_once(
    text,
    '''    logger.info("Создание и проверка резервной копии до остановки процессов Jupiter");\n    let _backup = create_and_verify_backup(&target, opt.delete_previous_backups, logger)?;\n    logger.info("Резервная копия проверена. Подготовка к установке патча");\n''',
    '''    if let Some(backup) = retry_state.verified_backup.as_ref() {\n        logger.info(format!(\n            "Повторная попытка: используется ранее созданная и проверенная резервная копия: {}",\n            backup.display()\n        ));\n        logger.info("Создание нового backup пропущено");\n    } else {\n        logger.info("Создание и проверка резервной копии до остановки процессов Jupiter");\n        let backup = create_and_verify_backup(&target, opt.delete_previous_backups, logger)?;\n        retry_state.verified_backup = Some(backup);\n        logger.info("Резервная копия проверена. Подготовка к установке патча");\n    }\n''',
    "reuse verified backup",
)
append = '''\n\npub fn run_update(opt: &InstallOptions, logger: &Arc<Logger>) -> Result<(), String> {\n    let mut retry_state = RetryState::default();\n    run_update_attempt(opt, logger, &mut retry_state)\n}\n\npub fn run_update_with_retry<F>(\n    opt: &InstallOptions,\n    logger: &Arc<Logger>,\n    mut ask_retry: F,\n) -> Result<(), String>\nwhere\n    F: FnMut(&str, bool) -> bool,\n{\n    let mut retry_state = RetryState::default();\n    let mut attempt = 1usize;\n    loop {\n        match run_update_attempt(opt, logger, &mut retry_state) {\n            Ok(()) => return Ok(()),\n            Err(error) => {\n                if opt.backup_only {\n                    return Err(error);\n                }\n                let backup_verified = retry_state.verified_backup.is_some();\n                logger.error(format!("Попытка установки {} завершилась ошибкой: {}", attempt, error));\n                if !ask_retry(&error, backup_verified) {\n                    logger.info("Повторная попытка установки отклонена пользователем");\n                    return Err(error);\n                }\n                attempt += 1;\n                if backup_verified {\n                    logger.warn(format!(\n                        "Повторная попытка установки {}: новый backup создаваться не будет, используется ранее проверенная резервная копия",\n                        attempt\n                    ));\n                } else {\n                    logger.warn(format!(\n                        "Повторная попытка установки {}: backup ещё не был успешно проверен, этап резервного копирования будет выполнен заново",\n                        attempt\n                    ));\n                }\n            }\n        }\n    }\n}\n'''
if "pub fn run_update_with_retry" not in text:
    text += append
path.write_text(text, encoding="utf-8")


# gui_v4.rs: ask Retry/Cancel on installation errors, both single and batch.
path = ROOT / "src" / "gui_v4.rs"
text = path.read_text(encoding="utf-8")
helper_anchor = '''unsafe fn show_force_help(hwnd: HWND) {\n'''
helper = '''unsafe fn ask_install_retry(hwnd: HWND, error: &str, backup_verified: bool) -> bool {\n    let backup_note = if backup_verified {\n        "Резервная копия уже создана и успешно проверена. При повторной попытке новый backup создаваться не будет."\n    } else {\n        "Резервная копия ещё не была успешно проверена. При повторной попытке этап создания backup будет выполнен заново."\n    };\n    let message = format!(\n        "Установка завершилась ошибкой:\\n\\n{}\\n\\n{}\\n\\nПовторить попытку установки?",\n        error, backup_note\n    );\n    MessageBoxW(\n        hwnd,\n        w(&message).as_ptr(),\n        w("JPatch2 — ошибка установки").as_ptr(),\n        MB_RETRYCANCEL | MB_ICONWARNING | MB_DEFBUTTON1,\n    ) == IDRETRY\n}\n\n'''
if "unsafe fn ask_install_retry" not in text:
    text = replace_once(text, helper_anchor, helper + helper_anchor, "GUI retry helper")

old_single = '''                        let result = updater::run_update(&options, &logger);\n                        let (code, message) = match result {\n'''
new_single = '''                        let result = if backup_only {\n                            updater::run_update(&options, &logger)\n                        } else {\n                            updater::run_update_with_retry(&options, &logger, |error, backup_verified| {\n                                unsafe { ask_install_retry(hwnd, error, backup_verified) }\n                            })\n                        };\n                        let (code, message) = match result {\n'''
text = replace_once(text, old_single, new_single, "single GUI retry")

old_batch = '''                            match updater::run_update(&options, &logger) {\n                                Ok(()) => {\n'''
new_batch = '''                            let result = if backup_only {\n                                updater::run_update(&options, &logger)\n                            } else {\n                                updater::run_update_with_retry(&options, &logger, |error, backup_verified| {\n                                    unsafe { ask_install_retry(hwnd, error, backup_verified) }\n                                })\n                            };\n                            match result {\n                                Ok(()) => {\n'''
text = replace_once(text, old_batch, new_batch, "batch GUI retry")
path.write_text(text, encoding="utf-8")


# main.rs: interactive CLI retry. --y keeps its existing meaning (initial batch confirmation only).
path = ROOT / "src" / "main.rs"
text = path.read_text(encoding="utf-8")
anchor = '''fn pause_before_exit() {\n'''
helper = '''fn confirm_retry(error: &str, backup_verified: bool) -> bool {\n    eprintln!("\\nОшибка установки: {}", error);\n    if backup_verified {\n        println!("Резервная копия уже успешно проверена. При повторе новый backup создаваться не будет.");\n    } else {\n        println!("Резервная копия ещё не была успешно проверена. При повторе backup будет создан заново.");\n    }\n    print!("Повторить попытку установки? [y/N]: ");\n    let _ = io::stdout().flush();\n    let mut answer = String::new();\n    if io::stdin().read_line(&mut answer).is_err() {\n        return false;\n    }\n    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")\n}\n\n'''
if "fn confirm_retry(" not in text:
    text = replace_once(text, anchor, helper + anchor, "CLI retry confirmation")

text = replace_once(
    text,
    '''fn run_single_cli(opt: &InstallOptions, logger: &Arc<Logger>) -> i32 {\n    match updater::run_update(opt, logger) {\n''',
    '''fn run_single_cli(opt: &InstallOptions, logger: &Arc<Logger>) -> i32 {\n    let result = if opt.backup_only {\n        updater::run_update(opt, logger)\n    } else {\n        updater::run_update_with_retry(opt, logger, confirm_retry)\n    };\n    match result {\n''',
    "single CLI retry",
)
text = replace_once(
    text,
    '''        match updater::run_update(&opt, logger) {\n            Ok(()) => {\n''',
    '''        let result = if backup_only {\n            updater::run_update(&opt, logger)\n        } else {\n            updater::run_update_with_retry(&opt, logger, confirm_retry)\n        };\n        match result {\n            Ok(()) => {\n''',
    "batch CLI retry",
)
path.write_text(text, encoding="utf-8")


# Version metadata.
path = ROOT / "Cargo.toml"
text = path.read_text(encoding="utf-8")
text = replace_once(text, 'version = "2.4.1"', 'version = "2.4.2"', "Cargo version")
path.write_text(text, encoding="utf-8")

path = ROOT / "build.rs"
text = path.read_text(encoding="utf-8")
text = text.replace("2.4.1.0", "2.4.2.0")
path.write_text(text, encoding="utf-8")

# README.
path = ROOT / "README.md"
text = path.read_text(encoding="utf-8")
text = replace_once(text, "Текущая версия: **2.4.1**.", "Текущая версия: **2.4.2**.", "README version")
anchor = "## Процессы и RemoteApp\n"
section = '''## Повтор установки после ошибки\n\nЕсли обычная установка завершается ошибкой, JPatch2 предлагает **повторить попытку**. Это работает в разовом и массовом GUI, а также в интерактивном CLI. В массовом режиме решение принимается отдельно для текущей установки; отказ от повтора переводит её в ошибку и обработка продолжается со следующей установкой.\n\nЕсли к моменту ошибки backup уже был успешно создан и полностью проверен, повторная попытка **не создаёт новый backup**. JPatch2 использует ранее проверенную резервную копию и сразу возвращается к этапу подготовки установки: остановке процессов текущего Jupiter, process guard, проверке файлов патча и распаковке. Это важно, в том числе если первая попытка успела частично записать файлы: новый backup не должен фиксировать уже частично обновлённое состояние.\n\nЕсли ошибка произошла до успешной проверки backup, при повторе резервное копирование выполняется заново. Состояние проверенного backup хранится только в рамках текущей операции JPatch2 и не переносится между отдельными запусками программы.\n\nРежим **«Только бэкап»** не использует цикл повторной установки.\n\n'''
if "## Повтор установки после ошибки" not in text:
    text = replace_once(text, anchor, section + anchor, "README retry section")
path.write_text(text, encoding="utf-8")

# CHANGELOG.
path = ROOT / "CHANGELOG.md"
text = path.read_text(encoding="utf-8")
entry = '''## 2.4.2 — 2026-10-14\n\n### Повтор установки\n\n- При ошибке обычной установки JPatch2 предлагает повторить попытку.\n- В разовом GUI повтор выполняется в той же операции; пользователь может повторять попытку до успеха или отказаться.\n- В массовом GUI вопрос задаётся отдельно для текущей установки; отказ фиксирует ошибку и позволяет продолжить следующую установку.\n- В интерактивном CLI добавлен такой же запрос на повтор. Параметр `--y` сохраняет прежний смысл и отключает только начальное подтверждение массовой операции.\n- Если backup уже был успешно создан и полностью проверен, при повторе новый backup **не создаётся**; используется ранее проверенная копия.\n- Если ошибка произошла до успешной проверки backup, этап резервного копирования при повторе выполняется заново.\n- Проверенный backup переиспользуется только в рамках текущей операции и не переносится между отдельными запусками JPatch2.\n- Режим «Только бэкап» не использует цикл повторной установки.\n\n'''
marker = "Все заметные изменения JPatch2 фиксируются в этом файле.\n\n"
if "## 2.4.2" not in text:
    text = replace_once(text, marker, marker + entry, "CHANGELOG 2.4.2")
path.write_text(text, encoding="utf-8")

print("JPatch2 2.4.2 retry patch applied")
