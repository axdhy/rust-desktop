//! Application paths, versioned settings and rotating file logs.
//!
//! ```
//! use desktop_core::{AppPaths, config, logger::{FileLogger, Level, LevelFilter}};
//! # fn main() -> std::io::Result<()> {
//! # let root = tempfile::tempdir()?;
//! let paths = AppPaths::new(root.path(), "org.example.client")?;
//! paths.prepare()?;
//! let mut settings: Vec<String> = config::load(paths.config(), 1)?;
//! settings.push("example".into());
//! config::save(paths.config(), 1, &settings)?;
//! let logger = FileLogger::new(paths.logs(), LevelFilter::Info, 5 * 1024 * 1024)?;
//! logger.write(Level::Info, "client", "Settings saved")?;
//! # Ok(()) }
//! ```
/// Shared native desktop release embedded in this build.
pub const RUNTIME_VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod config;
pub mod logger;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(base: impl AsRef<Path>, id: &str) -> io::Result<Self> {
        let valid = !id.is_empty()
            && id.len() <= 128
            && id.split('.').all(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            });
        let first = id.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserved = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (first.len() == 4
                && (first.starts_with("COM") || first.starts_with("LPT"))
                && first.as_bytes()[3].is_ascii_digit());
        if !valid || reserved {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid app identifier",
            ));
        }
        Ok(Self {
            root: base.as_ref().join(id),
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn config(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn cache(&self) -> PathBuf {
        self.root.join("cache")
    }
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }
    pub fn prepare(&self) -> io::Result<()> {
        for dir in [self.logs(), self.cache(), self.data()] {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated() {
        let dir = tempfile::tempdir().unwrap();
        let app = AppPaths::new(dir.path(), "org.example.app").unwrap();
        app.prepare().unwrap();
        app.prepare().unwrap();
        assert!(app.logs().is_dir());
        assert!(!AppPaths::new(dir.path(), "org.example.other")
            .unwrap()
            .root()
            .exists());
    }
    #[test]
    fn rejects_unsafe_names() {
        for id in ["", "..", "a/b", "a\\b", "C:foo", "NUL.txt", "com1", "a..b"] {
            assert!(AppPaths::new(".", id).is_err());
        }
    }
}
