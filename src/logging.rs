//! Logging (Laravel `Log`). stderr + optional daily/file channel.

use std::io::Write;
use std::sync::Mutex;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

impl Level {
    pub fn as_str(&self) -> &str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

pub struct Logger {
    pub level: Level,
    pub file: Option<std::path::PathBuf>,
}

impl Default for Logger {
    fn default() -> Self {
        Logger {
            level: Level::Debug,
            file: None,
        }
    }
}

static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

fn logger() -> &'static Mutex<Logger> {
    LOGGER.get_or_init(|| Mutex::new(Logger::default()))
}

/// Configure the global logger.
pub fn configure(level: Level, file: Option<std::path::PathBuf>) {
    let mut l = logger().lock().unwrap();
    l.level = level;
    if let Some(f) = &file {
        if let Some(parent) = f.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    l.file = file;
}

pub fn log(level: Level, message: &str) {
    let (min, file) = {
        let l = logger().lock().unwrap();
        (l.level, l.file.clone())
    };
    if level < min {
        return;
    }
    let ts = chrono::Utc::now().format("%Y-%m-%d %H:%M:%S");
    let line = format!("[{ts}] {}. {}", level.as_str(), message);
    let _ = writeln!(std::io::stderr(), "{line}");
    if let Some(f) = file {
        if let Ok(mut fh) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(f)
        {
            let _ = writeln!(fh, "{line}");
        }
    }
}

pub fn debug(msg: &str) {
    log(Level::Debug, msg);
}
pub fn info(msg: &str) {
    log(Level::Info, msg);
}
pub fn warn(msg: &str) {
    log(Level::Warn, msg);
}
pub fn error(msg: &str) {
    log(Level::Error, msg);
}
