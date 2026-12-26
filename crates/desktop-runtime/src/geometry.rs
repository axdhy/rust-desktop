use desktop_core::config;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{plugin, LogicalSize, Manager, RunEvent, WebviewWindow, Window, WindowEvent, Wry};

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Geometry {
    width: u32,
    height: u32,
    maximized: bool,
}

impl Geometry {
    fn fit(self, area: LogicalSize<u32>) -> Option<Self> {
        if self.width == 0 || self.height == 0 || area.width == 0 || area.height == 0 {
            return None;
        }
        Some(Self {
            width: self.width.min(area.width),
            height: self.height.min(area.height),
            ..self
        })
    }

    fn update(&mut self, size: LogicalSize<u32>, maximized: bool) {
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.maximized = maximized;
        if !maximized {
            self.width = size.width;
            self.height = size.height;
        }
    }
}

fn state_path(dir: &Path, label: &str) -> PathBuf {
    if label == "main" {
        return dir.join("window-state.json");
    }
    // Encode separators and preserve case on case-insensitive filesystems.
    let id: String = label.bytes().map(|b| format!("{b:02x}")).collect();
    dir.join(format!("window-state-{id}.json"))
}

fn read_state(path: &Path) -> io::Result<Option<Geometry>> {
    if !path.try_exists()? {
        return Ok(None);
    }
    let saved = config::load::<Geometry>(path, 1)?;
    if saved.width == 0 || saved.height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid saved size",
        ));
    }
    Ok(Some(saved))
}

#[derive(Clone, Copy)]
struct Tracking {
    geometry: Geometry,
    compact: bool,
    last_saved: Option<Geometry>,
}

impl Tracking {
    fn persist(&mut self, path: &Path) -> io::Result<()> {
        if self.last_saved == Some(self.geometry)
            || self.geometry.width == 0
            || self.geometry.height == 0
        {
            return Ok(());
        }
        // Never replace a file that became unreadable or incompatible during this session.
        read_state(path)?;
        config::save(path, 1, &self.geometry)?;
        self.last_saved = Some(self.geometry);
        Ok(())
    }
}

#[derive(Default)]
struct Windows(Mutex<HashMap<String, (PathBuf, Tracking)>>);

pub(super) fn pause(window: &WebviewWindow, compact: bool) {
    if let Some(windows) = window.try_state::<Windows>() {
        if let Some((_, state)) = windows.0.lock().unwrap().get_mut(window.label()) {
            state.compact = compact;
        }
    }
}

fn start(window: &Window) -> tauri::Result<()> {
    let path = state_path(&window.path().app_data_dir()?, window.label());
    let last_saved = read_state(&path)?;
    let scale = window.scale_factor()?;
    let size = window.inner_size()?.to_logical::<u32>(scale);
    let mut geometry = Geometry {
        width: size.width,
        height: size.height,
        maximized: window.is_maximized()?,
    };
    if let (Some(saved), Ok(Some(monitor))) = (last_saved, window.current_monitor()) {
        let area = monitor
            .work_area()
            .size
            .to_logical::<u32>(monitor.scale_factor());
        let outer = window.outer_size()?.to_logical::<u32>(scale);
        let available = LogicalSize::new(
            area.width
                .saturating_sub(outer.width.saturating_sub(size.width)),
            area.height
                .saturating_sub(outer.height.saturating_sub(size.height)),
        );
        if let Some(saved) = saved.fit(available) {
            if geometry.maximized {
                window.unmaximize()?;
            }
            window.set_size(LogicalSize::new(saved.width, saved.height))?;
            window.center()?;
            if saved.maximized {
                window.maximize()?;
            }
            geometry = saved;
        }
    }
    window.state::<Windows>().0.lock().unwrap().insert(
        window.label().into(),
        (
            path,
            Tracking {
                geometry,
                compact: false,
                last_saved,
            },
        ),
    );
    Ok(())
}

/// Register once for explicitly selected windows when the automatic main-window option is off.
pub fn remember_windows(labels: Vec<String>) -> plugin::TauriPlugin<Wry> {
    plugin::Builder::new("desktop-geometry")
        .setup(|app, _| {
            app.manage(Windows::default());
            Ok(())
        })
        .on_window_ready(move |window| {
            if labels.iter().any(|label| label == window.label()) {
                if let Err(e) = start(&window) {
                    eprintln!("Window restore failed: {e}");
                }
            }
        })
        .on_event(|app, event| {
            let (target, save, destroyed) = match event {
                RunEvent::WindowEvent { label, event, .. } => match event {
                    WindowEvent::Resized(_) => (Some(label), false, false),
                    WindowEvent::CloseRequested { .. } => (Some(label), true, false),
                    WindowEvent::Destroyed => (Some(label), true, true),
                    _ => return,
                },
                RunEvent::ExitRequested { .. } => (None, true, false),
                _ => return,
            };
            let windows = app.state::<Windows>();
            // Tauri serializes event delivery. Never hold the registry lock across
            // native window calls or configuration I/O.
            let labels = match target {
                Some(label) => vec![label.clone()],
                None => windows.0.lock().unwrap().keys().cloned().collect(),
            };
            for label in labels {
                let snapshot = {
                    let mut tracked = windows.0.lock().unwrap();
                    if destroyed {
                        tracked.remove(&label)
                    } else {
                        tracked.get(&label).cloned()
                    }
                };
                let Some((path, mut state)) = snapshot else {
                    continue;
                };
                if !destroyed && !state.compact {
                    if let Some(w) = app.get_webview_window(&label) {
                        if matches!(w.is_minimized(), Ok(false))
                            && matches!(w.is_fullscreen(), Ok(false))
                        {
                            if let (Ok(size), Ok(scale), Ok(max)) =
                                (w.inner_size(), w.scale_factor(), w.is_maximized())
                            {
                                let mut tracked = windows.0.lock().unwrap();
                                let Some((_, current)) = tracked.get_mut(&label) else {
                                    continue;
                                };
                                if !current.compact {
                                    current.geometry.update(size.to_logical(scale), max);
                                }
                                state = *current;
                            }
                        }
                    }
                }
                if save {
                    let previous = state.last_saved;
                    if let Err(e) = state.persist(&path) {
                        eprintln!("Window save failed: {e}");
                    } else if !destroyed && state.last_saved != previous {
                        if let Some((_, current)) = windows.0.lock().unwrap().get_mut(&label) {
                            current.last_saved = state.last_saved;
                        }
                    }
                }
            }
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_normal_size_and_limits_restore() {
        let mut g = Geometry::default();
        g.update(LogicalSize::new(1280, 720), false);
        g.update(LogicalSize::new(1920, 1080), true);
        g.update(LogicalSize::new(0, 0), false);
        assert_eq!(
            g,
            Geometry {
                width: 1280,
                height: 720,
                maximized: true
            }
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window-state.json");
        let area = LogicalSize::new(1024, 768);
        assert_eq!(config::load::<Geometry>(&path, 1).unwrap().fit(area), None);
        config::save(&path, 1, &g).unwrap();
        assert_eq!(
            config::load::<Geometry>(&path, 1).unwrap().fit(area),
            Some(Geometry { width: 1024, ..g })
        );
    }

    #[test]
    fn labels_are_isolated() {
        let root = Path::new("data");
        assert_eq!(state_path(root, "main"), root.join("window-state.json"));
        assert_ne!(state_path(root, "A"), state_path(root, "a"));
        assert_eq!(state_path(root, "../demo").parent(), Some(root));
    }

    #[test]
    fn skip_duplicate_writes_and_preserve_invalid_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = state_path(dir.path(), "main");
        let mut t = Tracking {
            geometry: Geometry {
                width: 800,
                height: 600,
                maximized: false,
            },
            compact: false,
            last_saved: None,
        };
        t.persist(&path).unwrap();
        let other = Geometry {
            width: 900,
            ..t.geometry
        };
        config::save(&path, 1, &other).unwrap();
        t.persist(&path).unwrap();
        assert_eq!(read_state(&path).unwrap(), Some(other));
        t.geometry.width = 1000;
        for raw in [
            "{",
            r#"{"version":2,"settings":{}}"#,
            r#"{"version":1,"settings":{"width":0,"height":1,"maximized":false}}"#,
        ] {
            std::fs::write(&path, raw).unwrap();
            assert!(t.persist(&path).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        }
        config::save(&path, 1, &other).unwrap();
        t.persist(&path).unwrap();
        assert_eq!(read_state(&path).unwrap(), Some(t.geometry));
    }
}
