use ico::{IconDir, IconDirEntry, IconImage, ResourceType};
use std::{
    env,
    fs::File,
    io,
    path::{Path, PathBuf},
};

/// Client build script settings for the Windows executable icon.
pub struct WindowsIcon {
    pub debug_corner: bool,
}

impl Default for WindowsIcon {
    fn default() -> Self {
        Self { debug_corner: true }
    }
}

impl WindowsIcon {
    /// Pass the returned path to tauri_build::WindowsAttributes::window_icon_path.
    /// Only Windows debug builds write a derived ICO under Cargo's OUT_DIR.
    pub fn prepare(&self, source: impl AsRef<Path>) -> io::Result<PathBuf> {
        let source = source.as_ref();
        println!("cargo:rerun-if-changed={}", source.display());
        let target = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        let profile = env::var("PROFILE").unwrap_or_default();
        if !self.enabled(&target, &profile) {
            return Ok(source.to_owned());
        }
        let out = env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("missing OUT_DIR"))?;
        let path = PathBuf::from(out).join("rust-desktop-debug.ico");
        let icons = decorate(IconDir::read(File::open(source)?)?)?;
        icons.write(File::create(&path)?)?;
        Ok(path)
    }

    fn enabled(&self, target: &str, profile: &str) -> bool {
        self.debug_corner && target == "windows" && profile == "debug"
    }
}

fn decorate(original: IconDir) -> io::Result<IconDir> {
    if original.resource_type() != ResourceType::Icon || original.entries().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected nonempty ICO",
        ));
    }
    let mut result = IconDir::new(ResourceType::Icon);
    for entry in original.entries() {
        let mut image = entry.decode()?;
        paint(&mut image);
        result.add_entry(IconDirEntry::encode_as_png(&image)?);
    }
    Ok(result)
}

fn paint(image: &mut IconImage) {
    let (w, h) = (image.width(), image.height());
    let short = w.min(h);
    let side = ((short as f32 * 0.375).round() as u32).max(8).min(short);
    for y in 0..side {
        for x in 0..side {
            let offset = (((h - side + y) * w + w - side + x) * 4) as usize;
            let pixel = &mut image.rgba_data_mut()[offset..offset + 4];
            if pixel[3] == 0 {
                continue;
            }
            // Supersample only RGB so the client's edge alpha stays intact.
            let mut sum = [0u32; 3];
            for j in 0..64 {
                let u = (x as f32 + ((j % 8) as f32 + 0.5) / 8.0) / side as f32 - 0.5;
                let v = (y as f32 + ((j / 8) as f32 + 0.5) / 8.0) / side as f32 - 0.5;
                let inside = (0.08 - u).max(0.0).hypot((0.08 - v).max(0.0)) <= 0.58;
                let u = u + 0.025;
                let d = (u + 0.045).max(0.0).hypot(v + 0.025);
                let letter = u >= -0.205 && d <= 0.255 && (u < -0.09 || d >= 0.15);
                let color = if !inside {
                    [pixel[0], pixel[1], pixel[2]]
                } else if letter {
                    [255, 255, 255]
                } else {
                    [228, 34, 48]
                };
                for k in 0..3 {
                    sum[k] += u32::from(color[k]);
                }
            }
            for k in 0..3 {
                pixel[k] = ((sum[k] + 32) / 64) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_windows_debug_defaults_on() {
        let config = WindowsIcon::default();
        assert!(config.enabled("windows", "debug"));
        assert!(!config.enabled("windows", "release"));
        assert!(!config.enabled("linux", "debug"));
        assert!(!WindowsIcon {
            debug_corner: false
        }
        .enabled("windows", "debug"));
    }

    #[test]
    fn every_frame_keeps_its_silhouette() {
        let mut input = IconDir::new(ResourceType::Icon);
        let sizes = [16, 24, 32, 48, 128, 256];
        for n in sizes {
            let mut rgba = [10, 20, 30, 127].repeat((n * n) as usize);
            *rgba.last_mut().unwrap() = 0;
            let image = IconImage::from_rgba_data(n, n, rgba);
            input.add_entry(IconDirEntry::encode_as_png(&image).unwrap());
        }
        let mut bytes = Vec::new();
        decorate(input).unwrap().write(&mut bytes).unwrap();
        let output = IconDir::read(io::Cursor::new(bytes)).unwrap();
        assert_eq!(output.entries().len(), sizes.len());
        for (entry, n) in output.entries().iter().zip(sizes) {
            let image = entry.decode().unwrap();
            assert_eq!((image.width(), image.height()), (n, n));
            let (pixels, remainder) = image.rgba_data().as_chunks::<4>();
            assert!(remainder.is_empty());
            let len = pixels.len();
            assert_eq!(pixels[len - 1][3], 0);
            assert!(pixels[..len - 1].iter().all(|p| p[3] == 127));
            assert_eq!(pixels[0], [10, 20, 30, 127]);
            let red = [228, 34, 48, 127];
            assert_eq!(pixels[len - 2], red);
            let right = len - n as usize - 1;
            assert_eq!(pixels[right], red);
            assert!(pixels.iter().any(|p| p[1] > 160 && p[2] > 160));
        }
    }
}
