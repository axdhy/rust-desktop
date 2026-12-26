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
    /// Use logs/ beside the running executable with a 100 MB total budget.
    pub fn for_exe(level: LevelFilter) -> io::Result<Self> {
        Self::for_exe_with_limit(level, DEFAULT_TOTAL_BYTES)
    }

    /// Resolve the executable directory on each launch. It must be writable.
    pub fn for_exe_with_limit(level: LevelFilter, limit: u64) -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe
            .parent()
            .ok_or_else(|| io::Error::other("missing executable directory"))?;
        Self::new(dir.join("logs"), level, limit)
    }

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
        let dir = std::path::absolute(dir)?;
        fs::create_dir_all(&dir)?;
        let path = dir.join("app.log");
        let mut size = active_size(&path)?;
        let mut archives = Archives::load(&dir)?;
        if size > limit {
            // Keep the newest bytes without splitting a UTF-8 character.
            let mut src = fs::File::open(&path)?;
            src.seek(SeekFrom::Start(size - limit))?;
            let mut tail = tempfile::NamedTempFile::new_in(&dir)?;
            let mut byte = [0];
            while src.read(&mut byte)? != 0 {
                if byte[0] & 0xc0 != 0x80 {
                    tail.write_all(&byte)?;
                    break;
                }
            }
            io::copy(&mut src, &mut tail)?;
            drop(src);
            size = tail.persist(&path)?.metadata()?.len();
        }
        archives.prune(&path, limit.saturating_sub(size))?;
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

    #[test]
    fn relative_directory_survives_cwd_change() {
        // Isolate the process-wide working directory from parallel tests.
        const CHILD: &str = "DESKTOP_CORE_LOGGER_CWD_CHILD";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            assert_eq!(std::env::current_dir().unwrap(), root);
            let logger = FileLogger::new("logs", LevelFilter::Info, 128).unwrap();
            std::env::set_current_dir(root.join("other")).unwrap();
            logger.write(Level::Info, "test", "new").unwrap();
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for dir in ["logs", "other/logs"] {
            fs::create_dir_all(root.join(dir)).unwrap();
            fs::write(root.join(dir).join("app.log.1"), [1; 128]).unwrap();
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "logger::tests::relative_directory_survives_cwd_change",
            ])
            .current_dir(root)
            .env(CHILD, root)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(!root.join("logs/app.log.1").exists());
        assert!(fs::read_to_string(root.join("logs/app.log"))
            .unwrap()
            .ends_with("new\n"));
        assert_eq!(
            fs::read(root.join("other/logs/app.log.1")).unwrap(),
            [1; 128]
        );
        assert!(!root.join("other/logs/app.log").exists());
    }

    #[cfg(windows)]
    #[test]
    fn failed_replacement_preserves_history() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let active = tmp.path().join("app.log");
        let archive = tmp.path().join("app.log.1");
        fs::write(&active, [2; 256]).unwrap();
        fs::write(&archive, [1; 64]).unwrap();
        // Allow reading the tail but deny replacement until the handle closes.
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&active)
            .unwrap();
        assert!(FileLogger::new(tmp.path(), LevelFilter::Info, 128).is_err());
        assert_eq!(fs::read(&active).unwrap(), [2; 256]);
        assert_eq!(fs::read(&archive).unwrap(), [1; 64]);
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
        drop(guard);
        FileLogger::new(tmp.path(), LevelFilter::Info, 128).unwrap();
        assert_eq!(fs::read(active).unwrap(), [2; 128]);
        assert!(!archive.exists());
    }

    #[test]
    fn logs_follow_relocated_executable() {
        const CHILD: &str = "DESKTOP_CORE_RELOCATED_TEST_EXE";
        if let Some(expected) = std::env::var_os(CHILD) {
            assert_eq!(std::env::current_exe().unwrap(), PathBuf::from(expected));
            let logger = FileLogger::for_exe(LevelFilter::Info).unwrap();
            assert_eq!(logger.limit, 100_000_000);
            logger.write(Level::Info, "test", "started").unwrap();
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("original");
        let moved = tmp.path().join("moved");
        let name = format!("client{}", std::env::consts::EXE_SUFFIX);
        fs::create_dir(&original).unwrap();
        fs::copy(std::env::current_exe().unwrap(), original.join(&name)).unwrap();
        let launch = |dir: &Path| {
            let exe = dir.join(&name);
            let status = std::process::Command::new(&exe)
                .args(["--exact", "logger::tests::logs_follow_relocated_executable"])
                .current_dir(tmp.path())
                .env(CHILD, &exe)
                .status()
                .unwrap();
            assert!(status.success());
        };
        launch(&original);
        fs::rename(&original, &moved).unwrap();
        launch(&moved);
        let log = fs::read_to_string(moved.join("logs/app.log")).unwrap();
        assert_eq!(log.matches("started").count(), 2);
        assert!(!original.exists());
        assert!(!tmp.path().join("logs").exists());
    }
}
