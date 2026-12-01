// SPDX-License-Identifier: GPL-3.0-only
// Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
// Copyright (C) 2026 bratietokone
// Original project: https://github.com/bratietokone/JPatch2

use chrono::Local;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type LogSink = Arc<dyn Fn(String) + Send + Sync + 'static>;

pub struct Logger {
    file: Option<Mutex<File>>,
    latest_file: Option<Mutex<File>>,
    path: PathBuf,
    latest_path: PathBuf,
    sink: Option<LogSink>,
    init_warning: Option<String>,
}

impl Logger {
    pub fn new(exe_dir: &Path, sink: Option<LogSink>) -> Arc<Self> {
        let log_dir = exe_dir.join("Log");
        let stamp = Local::now().format("%Y-%m-%d_%H-%M-%S_%3f").to_string();
        let log_path = log_dir.join(format!("JPatch2_{}.log", stamp));
        let latest_path = log_dir.join("JPatch2.log");
        let mut warnings = Vec::new();

        if let Err(e) = fs::create_dir_all(&log_dir) {
            warnings.push(format!(
                "Не удалось создать каталог журнала {}: {}",
                log_dir.display(),
                e
            ));
        }

        let file = match OpenOptions::new().create(true).write(true).open(&log_path) {
            Ok(f) => Some(Mutex::new(f)),
            Err(e) => {
                warnings.push(format!(
                    "Не удалось создать файл журнала {}: {}",
                    log_path.display(),
                    e
                ));
                None
            }
        };

        // JPatch2.log остаётся удобной ссылкой на последний запуск,
        // а timestamp-файл хранит историю всех запусков.
        let latest_file = match OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&latest_path)
        {
            Ok(f) => Some(Mutex::new(f)),
            Err(e) => {
                warnings.push(format!(
                    "Не удалось обновить файл последнего журнала {}: {}",
                    latest_path.display(),
                    e
                ));
                None
            }
        };

        Arc::new(Self {
            file,
            latest_file,
            path: log_path,
            latest_path,
            sink,
            init_warning: if warnings.is_empty() {
                None
            } else {
                Some(warnings.join("; "))
            },
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn latest_path(&self) -> &Path {
        &self.latest_path
    }
    pub fn init_warning(&self) -> Option<&str> {
        self.init_warning.as_deref()
    }

    fn write_line(file: &Option<Mutex<File>>, line: &str) {
        if let Some(file) = file {
            if let Ok(mut f) = file.lock() {
                let _ = writeln!(f, "{}", line);
                let _ = f.flush();
            }
        }
    }

    fn write(&self, level: &str, message: &str) {
        let line = format!(
            "{} [{}] {}",
            Local::now().format("%Y-%m-%d %H:%M:%S"),
            level,
            message
        );
        Self::write_line(&self.file, &line);
        Self::write_line(&self.latest_file, &line);
        if let Some(sink) = &self.sink {
            sink(line);
        }
    }

    pub fn info(&self, msg: impl AsRef<str>) {
        self.write("INFO", msg.as_ref());
    }
    pub fn warn(&self, msg: impl AsRef<str>) {
        self.write("WARN", msg.as_ref());
    }
    pub fn error(&self, msg: impl AsRef<str>) {
        self.write("ERROR", msg.as_ref());
    }
    pub fn success(&self, msg: impl AsRef<str>) {
        self.write("SUCCESS", msg.as_ref());
    }
}
