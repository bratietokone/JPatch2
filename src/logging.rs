use chrono::Local;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type LogSink = Arc<dyn Fn(String) + Send + Sync + 'static>;

pub struct Logger {
    file: Option<Mutex<File>>,
    sink: Option<LogSink>,
    path: PathBuf,
    init_warning: Option<String>,
}

impl Logger {
    pub fn new(exe_dir: &Path, sink: Option<LogSink>) -> Arc<Self> {
        let log_dir = exe_dir.join("Log");
        let log_path = log_dir.join("JPatch2.log");
        let mut warning = None;
        let file = match fs::create_dir_all(&log_dir)
            .and_then(|_| OpenOptions::new().create(true).truncate(true).write(true).open(&log_path))
        {
            Ok(f) => Some(Mutex::new(f)),
            Err(e) => {
                warning = Some(format!("Не удалось создать файл журнала {}: {}", log_path.display(), e));
                None
            }
        };

        Arc::new(Self { file, sink, path: log_path, init_warning: warning })
    }

    pub fn path(&self) -> &Path { &self.path }
    pub fn init_warning(&self) -> Option<&str> { self.init_warning.as_deref() }

    fn write(&self, level: &str, message: &str) {
        let line = format!("{} [{}] {}", Local::now().format("%Y-%m-%d %H:%M:%S"), level, message);
        if let Some(file) = &self.file {
            if let Ok(mut f) = file.lock() {
                let _ = writeln!(f, "{}", line);
                let _ = f.flush();
            }
        }
        if let Some(sink) = &self.sink { sink(line); }
    }

    pub fn info(&self, msg: impl AsRef<str>) { self.write("INFO", msg.as_ref()); }
    pub fn warn(&self, msg: impl AsRef<str>) { self.write("WARN", msg.as_ref()); }
    pub fn error(&self, msg: impl AsRef<str>) { self.write("ERROR", msg.as_ref()); }
    pub fn success(&self, msg: impl AsRef<str>) { self.write("SUCCESS", msg.as_ref()); }
}
