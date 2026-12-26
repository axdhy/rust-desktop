//! OS integration for desktop apps. Registration alone never enables login startup.
use tauri::{AppHandle, Builder, Runtime};
use tauri_plugin_autostart::{Error, ManagerExt};

pub fn register<R: Runtime>(builder: Builder<R>, hidden_arg: Option<&str>) -> Builder<R> {
    let mut plugin = tauri_plugin_autostart::Builder::new();
    if let Some(arg) = hidden_arg.filter(|a| !a.is_empty()) {
        plugin = plugin.arg(arg);
    }
    builder.plugin(plugin.build())
}

pub fn enabled<R: Runtime>(app: &AppHandle<R>) -> Result<bool, Error> {
    app.autolaunch().is_enabled()
}

pub fn set_enabled<R: Runtime>(app: &AppHandle<R>, wanted: bool) -> Result<(), Error> {
    let launch = app.autolaunch();
    if launch.is_enabled()? == wanted {
        return Ok(());
    }
    if wanted {
        launch.enable()
    } else {
        launch.disable()
    }
}
