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
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::Arc;
use updater::InstallOptions;
use winapi::um::fileapi::{CreateFileW, OPEN_EXISTING};
use winapi::um::handleapi::INVALID_HANDLE_VALUE;
use winapi::um::processenv::SetStdHandle;
use winapi::um::winbase::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
use winapi::um::wincon::{AttachConsole, ATTACH_PARENT_PROCESS};
use winapi::um::winnt::{FILE_SHARE_READ, FILE_SHARE_WRITE, GENERIC_WRITE};

fn w(s: &str) -> Vec<u16> { OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect() }

fn attach_parent_console() {
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 { return; }
        let h = CreateFileW(w("CONOUT$").as_ptr(), GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
            null_mut(), OPEN_EXISTING, 0, null_mut());
        if h != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_OUTPUT_HANDLE, h);
            SetStdHandle(STD_ERROR_HANDLE, h);
        }
    }
}

fn print_help() {
    println!("JPatch2 {}\n\nИспользование:\n  JPatch2.exe --target <root> --patch <archive.zip> [--force]\n\n--target: каталог установки, внутри которого находится JUPITER (например C:\\JP). Также можно указать сам каталог JUPITER.\nБез параметров запускается GUI.\n\n--force разрешает установку при отсутствующем/некорректном LAST_UPDATE и при установке не более нового патча.\nОбязательная проверка backup при --force НЕ отключается.", env!("CARGO_PKG_VERSION"));
}

fn parse_cli(args: &[String]) -> Result<InstallOptions, String> {
    let mut target = None;
    let mut patch = None;
    let mut force = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--target" => { i += 1; target = args.get(i).map(PathBuf::from); if target.is_none() { return Err("После --target требуется путь".into()); } }
            "--patch" => { i += 1; patch = args.get(i).map(PathBuf::from); if patch.is_none() { return Err("После --patch требуется путь".into()); } }
            "--force" => force = true,
            "--help" | "-h" | "/?" => return Err("__HELP__".into()),
            x => return Err(format!("Неизвестный параметр: {}", x)),
        }
        i += 1;
    }
    Ok(InstallOptions {
        target: target.ok_or_else(|| "Не указан --target".to_string())?,
        patch: patch.ok_or_else(|| "Не указан --patch".to_string())?,
        force,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        if let Err(e) = gui::run() {
            unsafe { winapi::um::winuser::MessageBoxW(null_mut(), w(&e).as_ptr(), w("JPatch2 - ошибка").as_ptr(), winapi::um::winuser::MB_OK | winapi::um::winuser::MB_ICONERROR); }
        }
        return;
    }

    attach_parent_console();
    let opt = match parse_cli(&args) {
        Ok(v) => v,
        Err(e) if e == "__HELP__" => { print_help(); return; }
        Err(e) => { eprintln!("Ошибка: {}", e); print_help(); std::process::exit(2); }
    };

    let sink: LogSink = Arc::new(|line| println!("{}", line));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("JPatch2.exe"));
    let exe_dir = exe.parent().unwrap_or_else(|| std::path::Path::new("."));
    let logger = Logger::new(exe_dir, Some(sink));
    if let Some(warn) = logger.init_warning() { logger.warn(warn); }
    logger.info(format!("JPatch2 {} запущен", env!("CARGO_PKG_VERSION")));
    logger.info("Режим: CLI");
    logger.info(format!("Лог: {}", logger.path().display()));

    match updater::run_update(&opt, &logger) {
        Ok(()) => std::process::exit(0),
        Err(e) => { logger.error(&e); eprintln!("Ошибка: {}", e); std::process::exit(10); }
    }
}
