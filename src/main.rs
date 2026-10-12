#![windows_subsystem = "windows"]

#[cfg(not(windows))]
compile_error!("JPatch2 собирается только для Windows");

#[path = "gui_v3.rs"]
mod gui;
mod ini;
mod logging;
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
use winapi::um::wincon::{AllocConsole, AttachConsole, SetConsoleCP, SetConsoleOutputCP, ATTACH_PARENT_PROCESS};
use winapi::um::winnt::{FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_READ, GENERIC_WRITE};

const CP_UTF8: u32 = 65001;

fn w(s: &str) -> Vec<u16> { OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() }

fn attach_console() {
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            let _ = AllocConsole();
        }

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

        // Rust пишет UTF-8. Переводим Windows Console Host на UTF-8,
        // чтобы русский текст не зависел от системной OEM-кодировки.
        SetConsoleOutputCP(CP_UTF8);
        SetConsoleCP(CP_UTF8);
    }
}

fn print_help() {
    println!(
        "JPatch2 {}\n\nИспользование:\n  JPatch2.exe --target <root> --patch <archive.zip> [--force] [--silent]\n  JPatch2.exe --all --patch <archive.zip> [--force] [--y] [--silent]\n\nРазовое обновление:\n  --target <root>   Каталог установки, внутри которого находится JUPITER (например C:\\JP). Также можно указать сам каталог JUPITER.\n\nМассовое обновление:\n  --all             Найти все установки Jupiter и обновить их последовательно.\n  --y               Не спрашивать подтверждение перед массовым обновлением.\n\nОбщие параметры:\n  --patch <zip>     ZIP-архив обновления.\n  --force           Разрешить принудительную установку по действующим правилам JPatch2.\n  --silent          Не ожидать нажатия клавиши перед завершением CLI.\n  --help, -h, /?    Показать эту справку.\n\nБез параметров запускается GUI.\n\nРезервная копия и её обязательная проверка при --force НЕ отключаются.",
        env!("CARGO_PKG_VERSION")
    );
}

#[derive(Debug)]
enum CliMode {
    Single(InstallOptions),
    Batch {
        patch: PathBuf,
        force: bool,
        assume_yes: bool,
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
    let mut i = 0usize;

    while i < args.len() {
        match args[i].as_str() {
            "--target" => {
                i += 1;
                target = args.get(i).map(PathBuf::from);
                if target.is_none() { return Err("После --target требуется путь".into()); }
            }
            "--patch" => {
                i += 1;
                patch = args.get(i).map(PathBuf::from);
                if patch.is_none() { return Err("После --patch требуется путь".into()); }
            }
            "--force" => force = true,
            "--all" => all = true,
            "--y" => assume_yes = true,
            "--silent" => silent = true,
            "--help" | "-h" | "/?" => return Err("__HELP__".into()),
            x => return Err(format!("Неизвестный параметр: {}", x)),
        }
        i += 1;
    }

    let patch = patch.ok_or_else(|| "Не указан --patch".to_string())?;
    let mode = if all {
        if target.is_some() {
            return Err("Параметры --all и --target нельзя использовать одновременно".into());
        }
        CliMode::Batch { patch, force, assume_yes }
    } else {
        if assume_yes {
            return Err("Параметр --y используется только вместе с --all".into());
        }
        CliMode::Single(InstallOptions {
            target: target.ok_or_else(|| "Не указан --target (или используйте --all для массового обновления)".to_string())?,
            patch,
            force,
        })
    };

    Ok(CliOptions { mode, silent })
}

fn confirm_batch() -> bool {
    print!("\nЗапустить массовое обновление найденных установок? [y/N]: ");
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
    // cmd /C pause даёт именно ожидание одной клавиши, а не Enter.
    let _ = std::process::Command::new("cmd.exe")
        .args(["/C", "pause >nul"])
        .status();
}

fn make_logger() -> Arc<Logger> {
    let sink: LogSink = Arc::new(|line| println!("{}", line));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
    let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    let logger = Logger::new(exe_dir, Some(sink));
    if let Some(warn) = logger.init_warning() { logger.warn(warn); }
    logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
    logger.info("Режим: CLI");
    logger.info(format!("Лог запуска: {}", logger.path().display()));
    logger.info(format!("Последний лог: {}", logger.latest_path().display()));
    logger
}

fn run_single_cli(opt: &InstallOptions, logger: &Arc<Logger>) -> i32 {
    match updater::run_update(opt, logger) {
        Ok(()) => 0,
        Err(e) => {
            logger.error(&e);
            eprintln!("Ошибка: {}", e);
            10
        }
    }
}

fn run_batch_cli(patch: PathBuf, force: bool, assume_yes: bool, logger: &Arc<Logger>) -> i32 {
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

    logger.info(format!("Массовое обновление: найдено установок {}", installations.len()));
    for target in &installations {
        logger.info(format!("Найдена установка: {}", target.display()));
    }

    if !assume_yes && !confirm_batch() {
        logger.info("Массовое обновление отменено пользователем до запуска");
        println!("Массовое обновление отменено.");
        return 0;
    }

    let total = installations.len();
    let mut success = 0usize;
    let mut errors = 0usize;

    for (index, target) in installations.into_iter().enumerate() {
        let n = index + 1;
        logger.info(format!("========== [{}/{}] {} ==========" , n, total, target.display()));
        println!("\n[{}/{}] {}", n, total, target.display());
        let opt = InstallOptions {
            target: target.clone(),
            patch: patch.clone(),
            force,
        };
        match updater::run_update(&opt, logger) {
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

    let summary = format!("Массовое обновление завершено. Успешно: {}, ошибок: {}", success, errors);
    if errors == 0 { logger.success(&summary); } else { logger.warn(&summary); }
    println!("\n{}", summary);
    if errors == 0 { 0 } else { 10 }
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
        CliMode::Single(opt) => run_single_cli(&opt, &logger),
        CliMode::Batch { patch, force, assume_yes } => run_batch_cli(patch, force, assume_yes, &logger),
    };

    if !cli.silent {
        pause_before_exit();
    }
    std::process::exit(exit_code);
}
