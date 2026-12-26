//! Per-process file logger. One active file and one previous generation.
pub use log::{Level, LevelFilter};
use log::{Log, Metadata, Record};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct FileLogger {
    path: PathBuf,
    level: LevelFilter,
    limit: u64,
    lock: Mutex<()>,
}

impl FileLogger {
    pub fn new(dir: impl AsRef<Path>, level: LevelFilter, limit: u64) -> io::Result<Self> {
        if limit < 128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "log size below 128 bytes",
            ));
        }
        fs::create_dir_all(dir.as_ref())?;
        Ok(Self {
            path: dir.as_ref().join("app.log"),
            level,
            limit,
            lock: Mutex::new(()),
        })
    }
    pub fn install(self) -> Result<(), log::SetLoggerError> {
        let level = self.level;
        log::set_boxed_logger(Box::new(self))?;
        log::set_max_level(level);
        Ok(())
    }
    pub fn write(&self, level: Level, target: &str, message: &str) -> io::Result<()> {
        if level > self.level {
            return Ok(());
        }
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let mut line = format!("{ts} {level} {target} {message}").replace(['\r', '\n'], " ");
        if line.len() as u64 >= self.limit {
            let mut end = self.limit as usize - 4;
            while !line.is_char_boundary(end) {
                end -= 1
            }
            line.truncate(end);
            line.push_str("...");
        }
        line.push('\n');
        let _guard = self
            .lock
            .lock()
            .map_err(|_| io::Error::other("log lock poisoned"))?;
        match fs::metadata(&self.path) {
            Ok(meta) if meta.len().saturating_add(line.len() as u64) > self.limit => {
                fs::rename(&self.path, self.path.with_extension("log.1"))?;
            }
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?
            .write_all(line.as_bytes())
    }
}
impl Log for FileLogger {
    fn enabled(&self, m: &Metadata) -> bool {
        m.level() <= self.level
    }
    fn log(&self, r: &Record) {
        if self.enabled(r.metadata()) {
            if let Err(e) = self.write(r.level(), r.target(), &r.args().to_string()) {
                eprintln!("file logger: {e}");
            }
        }
    }
    fn flush(&self) {}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_rotation_and_filter() {
        let dir = tempfile::tempdir().unwrap();
        let logger = FileLogger::new(dir.path(), LevelFilter::Info, 128).unwrap();
        logger.write(Level::Debug, "ignored", "skip").unwrap();
        assert!(!logger.path.exists());
        for _ in 0..4 {
            logger
                .write(Level::Info, "app", &"中文".repeat(60))
                .unwrap();
        }
        for file in ["app.log", "app.log.1"] {
            let text = fs::read_to_string(dir.path().join(file)).unwrap();
            assert!(text.len() <= 128 && text.ends_with("...\n"));
        }
    }
}
