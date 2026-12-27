/// Shared native desktop release embedded in this build.
pub const RUNTIME_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(feature = "autostart")]
pub mod autostart;

#[cfg(all(windows, desktop_debug))]
mod cdp;

mod geometry;
pub use geometry::remember_windows;
use serde::Deserialize;
use std::{io, sync::Mutex};
use tauri::{
    image::Image,
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Builder, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry,
};

/// One independent runtime per application. The app supplies its own Tauri identifier.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub label: String,
    pub title: String,
    pub remember_size: bool,
    pub size: [u32; 2],
    pub compact_size: [u32; 2],
    pub single_instance: bool,
    pub tray: bool,
    pub close_to_tray: bool,
    pub open_text: Option<String>,
    pub exit_text: String,
    pub hidden_arg: String,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            label: "main".into(),
            title: "Desktop".into(),
            remember_size: false,
            size: [1100, 740],
            compact_size: [390, 280],
            single_instance: true,
            tray: false,
            close_to_tray: false,
            open_text: None,
            exit_text: "退出".into(),
            hidden_arg: "--hidden".into(),
        }
    }
}

pub fn show(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

impl RuntimeConfig {
    pub fn validate(&self) -> io::Result<()> {
        if self.label.trim().is_empty()
            || self.title.trim().is_empty()
            || self.size.contains(&0)
            || self.compact_size.contains(&0)
            || (self.close_to_tray && !self.tray)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid desktop runtime configuration",
            ));
        }
        Ok(())
    }

    fn hidden(&self, args: impl IntoIterator<Item = String>) -> bool {
        self.tray && !self.hidden_arg.is_empty() && args.into_iter().any(|s| s == self.hidden_arg)
    }

    pub fn builder(&self) -> Builder<Wry> {
        let mut builder = Builder::default();
        if self.remember_size {
            builder = builder.plugin(remember_windows(vec![self.label.clone()]));
        }
        if !self.single_instance {
            return builder;
        }
        let config = self.clone();
        builder.plugin(tauri_plugin_single_instance::init(move |app, args, _| {
            if !config.hidden(args) {
                show(app, &config.label);
            }
        }))
    }

    /// Apps may add navigation handlers, initialization scripts and native commands.
    pub fn window<'a>(&self, app: &'a App, url: WebviewUrl) -> WebviewWindowBuilder<'a, Wry, App> {
        let builder = WebviewWindowBuilder::new(app, &self.label, url)
            .title(&self.title)
            .inner_size(self.size[0] as f64, self.size[1] as f64)
            .visible(!self.hidden(std::env::args()));
        #[cfg(all(windows, desktop_debug))]
        if let Some(args) = cdp::arguments() {
            return builder.additional_browser_args(args);
        }
        builder
    }

    /// Select the process-wide preferred port before creating any WebView.
    /// Returns false outside Windows Debug or after selection.
    pub fn cdp_port(port: std::num::NonZeroU16) -> bool {
        #[cfg(all(windows, desktop_debug))]
        {
            cdp::configure(port)
        }
        #[cfg(not(all(windows, desktop_debug)))]
        {
            let _ = port;
            false
        }
    }

    /// Prepare auto-created Tauri windows before passing the context to run.
    pub fn prepare_context(context: &mut tauri::Context<Wry>) {
        #[cfg(all(windows, desktop_debug))]
        for window in &mut context.config_mut().app.windows {
            if window.create
                && window.additional_browser_args.is_none()
                && window.proxy_url.is_none()
            {
                window.additional_browser_args = cdp::arguments().map(str::to_owned);
            }
        }
        #[cfg(not(all(windows, desktop_debug)))]
        let _ = context;
    }

    pub fn compact_size(&self) -> LogicalSize<f64> {
        LogicalSize::new(self.compact_size[0] as f64, self.compact_size[1] as f64)
    }

    /// Install the tray using the application's default window icon.
    pub fn install_tray(&self, app: &App) -> tauri::Result<()> {
        self.install_tray_with_icon(app, None)
    }

    /// Install the tray with an optional client icon, leaving window icons unchanged.
    /// Call this instead of [Self::install_tray] after creating the main window.
    /// When the tray is disabled, no icon is required.
    ///
    /// ```no_run
    /// fn setup(config: &desktop_runtime::RuntimeConfig, app: &tauri::App,
    ///          custom: Option<tauri::image::Image<'_>>) -> tauri::Result<()> {
    ///     match custom {
    ///         Some(icon) => config.install_tray_with_icon(app, Some(icon)),
    ///         None => config.install_tray(app),
    ///     }
    /// }
    /// ```
    pub fn install_tray_with_icon(&self, app: &App, icon: Option<Image<'_>>) -> tauri::Result<()> {
        self.validate()?;
        if !self.tray {
            return Ok(());
        }
        let main = app
            .get_webview_window(&self.label)
            .ok_or_else(|| io::Error::other("missing runtime window"))?;
        let icon = tray_icon(icon, app.default_window_icon())?;
        let open = self
            .open_text
            .clone()
            .unwrap_or_else(|| format!("打开 {}", self.title));
        let menu = MenuBuilder::new(app)
            .text("runtime.open", open)
            .text("runtime.exit", &self.exit_text)
            .build()?;
        let label = self.label.clone();
        let click_label = label.clone();
        TrayIconBuilder::new()
            .icon(icon)
            .tooltip(&self.title)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(move |app, event| match event.id().as_ref() {
                "runtime.open" => show(app, &label),
                "runtime.exit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(move |tray, event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    show(tray.app_handle(), &click_label);
                }
            })
            .build(app)?;
        if self.close_to_tray {
            let window = main.clone();
            main.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    if window.hide().is_ok() {
                        api.prevent_close();
                    }
                }
            });
        }
        Ok(())
    }
}

fn tray_icon<'a>(custom: Option<Image<'a>>, default: Option<&Image<'a>>) -> io::Result<Image<'a>> {
    let icon = custom
        .or_else(|| default.cloned())
        .ok_or_else(|| io::Error::other("missing tray icon"))?;
    // Tauri silently drops icons that cannot be converted to tray icons.
    let pixels = u64::from(icon.width()) * u64::from(icon.height());
    if pixels == 0 || pixels.checked_mul(4) != Some(icon.rgba().len() as u64) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid tray icon RGBA data",
        ));
    }
    Ok(icon)
}

#[derive(Default)]
pub struct CompactWindow(Mutex<Option<WindowState>>);
struct WindowState {
    size: PhysicalSize<u32>,
    position: PhysicalPosition<i32>,
    maximized: bool,
}

// Commit the saved state only after every native operation succeeds.
fn enter_compact<T, E>(
    saved: &mut Option<T>,
    snapshot: impl FnOnce() -> Result<T, E>,
    apply: impl FnOnce() -> Result<(), E>,
    rollback: impl FnOnce(Option<&T>),
) -> Result<(), E> {
    let previous = match snapshot() {
        Ok(previous) => previous,
        Err(error) => {
            rollback(None);
            return Err(error);
        }
    };
    if let Err(error) = apply() {
        rollback(Some(&previous));
        return Err(error);
    }
    *saved = Some(previous);
    Ok(())
}

impl CompactWindow {
    pub fn set(
        &self,
        window: &WebviewWindow,
        compact: bool,
        size: LogicalSize<f64>,
    ) -> tauri::Result<()> {
        let mut saved = self.0.lock().unwrap();
        if compact && saved.is_none() {
            let maximized = window.is_maximized()?;
            geometry::pause(window, true);
            return enter_compact(
                &mut saved,
                || {
                    if maximized {
                        window.unmaximize()?;
                    }
                    Ok(WindowState {
                        size: window.inner_size()?,
                        position: window.outer_position()?,
                        maximized,
                    })
                },
                || {
                    window.set_size(size)?;
                    window.set_always_on_top(true)
                },
                |previous| {
                    if let Some(state) = previous {
                        let _ = window.set_size(state.size);
                        let _ = window.set_position(state.position);
                    }
                    if maximized {
                        let _ = window.maximize();
                    }
                    geometry::pause(window, false);
                },
            );
        }
        if !compact {
            if let Some(state) = saved.as_ref() {
                window.set_size(state.size)?;
                window.set_position(state.position)?;
                if state.maximized {
                    window.maximize()?;
                }
                window.set_always_on_top(false)?;
                *saved = None;
                geometry::pause(window, false);
                return Ok(());
            }
        }
        window.set_always_on_top(compact)
    }
}

/// Position a window on the chosen monitor, including monitors left of the primary.
pub fn visible_position(
    position: [i32; 2],
    size: [u32; 2],
    origin: [i32; 2],
    work_area: [u32; 2],
) -> [i32; 2] {
    std::array::from_fn(|i| {
        let room = work_area[i].saturating_sub(size[i]);
        position[i].clamp(origin[i], origin[i].saturating_add_unsigned(room))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn compact_failure_rolls_back_and_allows_retry() {
        let mut saved = None;
        let mut restored = None;
        let result = enter_compact(
            &mut saved,
            || Ok(800),
            || Err("resize"),
            |old| restored = old.copied(),
        );
        assert_eq!(result, Err("resize"));
        assert_eq!(restored, Some(800));
        assert!(saved.is_none());
        enter_compact(&mut saved, || Ok(900), || Ok::<_, ()>(()), |_| panic!()).unwrap();
        assert_eq!(saved, Some(900));
    }

    #[test]
    fn compact_snapshot_failure_resumes_tracking() {
        let mut saved: Option<u32> = None;
        let mut paused = true;
        let result = enter_compact(
            &mut saved,
            || Err("snapshot"),
            || panic!(),
            |old| {
                assert!(old.is_none());
                paused = false;
            },
        );
        assert!(result.is_err() && !paused && saved.is_none());
    }

    #[test]
    fn respects_secondary_monitor_and_oversize() {
        assert_eq!(
            visible_position([200, -20], [300, 200], [-1920, 0], [1920, 1080]),
            [-300, 0]
        );
        assert_eq!(
            visible_position([80, 40], [3000, 2000], [10, 20], [800, 600]),
            [10, 20]
        );
    }

    use super::*;
    #[test]
    fn tray_icon_prefers_client_and_falls_back_to_window() {
        let window = Image::new(&[0, 0, 0, 255], 1, 1);
        let custom = Image::new(&[255, 0, 0, 255], 1, 1);
        let selected = tray_icon(Some(custom.clone()), Some(&window)).unwrap();
        assert_eq!(selected.rgba(), custom.rgba());
        assert!(tray_icon(Some(custom), None).is_ok());
        assert_eq!(
            tray_icon(None, Some(&window)).unwrap().rgba(),
            window.rgba()
        );
        assert!(tray_icon(None, None).is_err());
    }

    #[test]
    fn rejects_invalid_tray_pixels_even_with_a_default() {
        let window = Image::new(&[0, 0, 0, 255], 1, 1);
        for invalid in [
            Image::new(&[], 0, 0),
            Image::new(&[0; 3], 1, 1),
            Image::new(&[], u32::MAX, u32::MAX),
        ] {
            assert!(tray_icon(Some(invalid), Some(&window)).is_err());
        }
    }

    #[test]
    fn trayless_apps_stay_visible() {
        let mut config = RuntimeConfig::default();
        assert!(config.validate().is_ok());
        assert!(!config.hidden(["--hidden".to_string()]));
        config.close_to_tray = true;
        assert!(config.validate().is_err());
        config.tray = true;
        assert!(config.validate().is_ok());
        assert!(config.hidden(["--hidden".to_string()]));
    }
    #[test]
    fn rejects_invalid_sizes() {
        let config = RuntimeConfig {
            compact_size: [0, 200],
            ..Default::default()
        };
        assert!(config.validate().is_err());
    }
}
