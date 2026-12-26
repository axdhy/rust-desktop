//! Per-process file logger. Use one logger per directory.
pub use log::{Level, LevelFilter};
use log::{Log, Metadata, Record};
use std::{
    collections::VecDeque,
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

/// Decimal 100 MB, including all archives.
pub const DEFAULT_TOTAL_BYTES: u64 = 100_000_000;

#[derive(Default)]
struct Archives {
    files: VecDeque<(u64, u64)>,
    bytes: u128,
}

fn active_size(path: &Path) -> io::Result<u64> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(meta.len()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected regular app.log",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

impl Archives {
    fn load(dir: &Path) -> io::Result<Self> {
        let mut archives = Self::default();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(suffix) = name.to_str().and_then(|n| n.strip_prefix("app.log.")) else {
                continue;
            };
            let Ok(id) = suffix.parse::<u64>() else {
                continue;
            };
            if id == 0 || suffix != id.to_string() || !entry.file_type()?.is_file() {
                continue;
            }
            let size = entry.metadata()?.len();
            archives.files.push_back((id, size));
            archives.bytes += u128::from(size);
        }
        archives.files.make_contiguous().sort_unstable();
        Ok(archives)
    }

    fn rotate(&mut self, path: &Path, size: u64) -> io::Result<()> {
        let mut id = self.files.back().map_or(0, |f| f.0);
        loop {
            id = id
                .checked_add(1)
                .ok_or_else(|| io::Error::other("archive index exhausted"))?;
            let dest = path.with_extension(format!("log.{id}"));
            match fs::symlink_metadata(&dest) {
                Ok(_) => continue,
                Err(e) if e.kind() == io::ErrorKind::NotFound => fs::rename(path, dest)?,
                Err(e) => return Err(e),
            }
            self.files.push_back((id, size));
            self.bytes += u128::from(size);
            return Ok(());
        }
    }

    fn prune(&mut self, path: &Path, available: u64) -> io::Result<()> {
        while self.bytes > u128::from(available) {
            let (id, size) = self.files[0];
            match fs::remove_file(path.with_extension(format!("log.{id}"))) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
            self.files.pop_front();
            self.bytes -= u128::from(size);
        }
        Ok(())
    }
}

pub struct FileLogger {
    path: PathBuf,
    level: LevelFilter,
    limit: u64,
    archives: Mutex<Archives>,
}

impl FileLogger {
    /// Keep up to 100 MB across current and archived logs.
    pub fn with_default_limit(dir: impl AsRef<Path>, level: LevelFilter) -> io::Result<Self> {
        Self::new(dir, level, DEFAULT_TOTAL_BYTES)
    }

    /// Enforce a total byte budget (minimum 128), including existing logs.
    pub fn new(dir: impl AsRef<Path>, level: LevelFilter, limit: u64) -> io::Result<Self> {
        if limit < 128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "log size below 128 bytes",
            ));
        }
        fs::create_dir_all(dir.as_ref())?;
        let path = dir.as_ref().join("app.log");
        let size = active_size(&path)?;
        let mut archives = Archives::load(dir.as_ref())?;
        archives.prune(&path, limit.saturating_sub(size))?;
        if size > limit {
            // Keep the newest bytes without splitting a UTF-8 character.
            let mut src = fs::File::open(&path)?;
            src.seek(SeekFrom::Start(size - limit))?;
            let mut tail = tempfile::NamedTempFile::new_in(dir.as_ref())?;
            let mut byte = [0];
            while src.read(&mut byte)? != 0 {
                if byte[0] & 0xc0 != 0x80 {
                    tail.write_all(&byte)?;
                    break;
                }
            }
            io::copy(&mut src, &mut tail)?;
            drop(src);
            tail.persist(&path)?;
        }
        Ok(Self {
            path,
            level,
            limit,
            archives: Mutex::new(archives),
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
        let mut archives = self
            .archives
            .lock()
            .map_err(|_| io::Error::other("log lock poisoned"))?;
        let mut size = active_size(&self.path)?;
        let incoming = line.len() as u64;
        // Allow a single long record to exceed the soft segment target.
        let target = (self.limit / 8).clamp(128, 5_000_000);
        if size > 0 && size > target.saturating_sub(incoming) {
            archives.rotate(&self.path, size)?;
            size = 0;
        }
        archives.prune(&self.path, self.limit - size - incoming)?;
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
        let text = fs::read_to_string(&logger.path).unwrap();
        assert!(text.len() <= 128 && text.ends_with("...\n"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn multiple_archives_across_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        for round in 0..2 {
            let logger = FileLogger::new(path, LevelFilter::Info, 1024).unwrap();
            for i in 0..10 {
                logger
                    .write(
                        Level::Info,
                        "app",
                        &format!("{round}-{i} {}", "x".repeat(80)),
                    )
                    .unwrap();
                let total: u64 = fs::read_dir(path)
                    .unwrap()
                    .map(|f| f.unwrap().metadata().unwrap().len())
                    .sum();
                assert!(total <= 1024);
            }
        }
        assert!(!path.join("app.log.1").exists());
        for id in 12..=19 {
            let text = fs::read_to_string(path.join(format!("app.log.{id}"))).unwrap();
            assert!(text.contains(&format!("1-{} ", id - 11)));
        }
    }

    #[test]
    fn legacy_exact_budget_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let other = [
            "app.log.01",
            "app.log.bak",
            "app.log.0",
            "other.log.1",
            "app.log.1.tmp",
        ];
        for name in other {
            fs::write(path.join(name), [1; 500]).unwrap();
        }
        for name in ["app.log.1", "app.log.2", "app.log.10", "app.log"] {
            fs::write(path.join(name), [2; 64]).unwrap();
        }
        assert_eq!(
            FileLogger::with_default_limit(path, LevelFilter::Info)
                .unwrap()
                .limit,
            100_000_000
        );
        FileLogger::new(path, LevelFilter::Info, 256).unwrap();
        assert!(path.join("app.log.1").exists());
        FileLogger::new(path, LevelFilter::Info, 255).unwrap();
        assert!(!path.join("app.log.1").exists());
        assert!(path.join("app.log.2").exists());
        FileLogger::new(path, LevelFilter::Info, 128).unwrap();
        assert!(!path.join("app.log.2").exists());
        assert!(path.join("app.log.10").exists());
        for name in other {
            assert_eq!(fs::read(path.join(name)).unwrap(), [1; 500]);
        }
        fs::write(path.join("app.log"), "中".repeat(60)).unwrap();
        let logger = FileLogger::new(path, LevelFilter::Info, 128).unwrap();
        assert_eq!(fs::read_to_string(logger.path).unwrap(), "中".repeat(42));
        assert!(!path.join("app.log.10").exists());
        assert!(FileLogger::new(path, LevelFilter::Info, 127).is_err());
    }
}
