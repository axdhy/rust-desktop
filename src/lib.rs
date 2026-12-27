//! Public API for desktop clients. All native functionality ships together.
//! Registration does not enable startup, start downloads or install updates.
#[cfg(all(windows, desktop_debug))]
pub mod cdp;

pub use desktop_core::{config, logger, AppPaths};
pub use desktop_runtime::{
    autostart, remember_windows, show, visible_position, CompactWindow,
    RuntimeConfig as DesktopConfig,
};

pub const RUNTIME_VERSION: &str = env!("CARGO_PKG_VERSION");

mod entry;
#[doc(hidden)]
pub use entry::check_version;

/// Compose the native plugins before adding application-specific setup and IPC.
pub struct Desktop {
    config: DesktopConfig,
    startup_control: bool,
}

impl Desktop {
    pub fn new(config: DesktopConfig) -> Self {
        Self {
            config,
            startup_control: false,
        }
    }

    /// Exposes login startup controls without changing OS settings.
    pub fn with_startup_control(mut self, enabled: bool) -> Self {
        self.startup_control = enabled;
        self
    }

    pub fn config(&self) -> &DesktopConfig {
        &self.config
    }

    pub fn builder(&self) -> std::io::Result<tauri::Builder<tauri::Wry>> {
        self.config.validate()?;
        let mut builder = self.config.builder();
        if self.startup_control {
            let arg = self.config.tray.then_some(self.config.hidden_arg.as_str());
            builder = autostart::register(builder, arg);
        }
        Ok(builder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_release() {
        assert_eq!(RUNTIME_VERSION, desktop_core::RUNTIME_VERSION);
        assert_eq!(RUNTIME_VERSION, desktop_runtime::RUNTIME_VERSION);
    }

    #[test]
    fn no_side_effects_by_default() {
        let app = Desktop::new(DesktopConfig::default());
        assert!(!app.startup_control);
        let invalid = DesktopConfig {
            close_to_tray: true,
            tray: false,
            ..Default::default()
        };
        assert!(Desktop::new(invalid).builder().is_err());
    }
}
