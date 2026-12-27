fn main() {
    println!("cargo:rustc-check-cfg=cfg(desktop_debug)");
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        println!("cargo:rustc-cfg=desktop_debug");
    }
    desktop_updater::check(env!("CARGO_PKG_VERSION"));
    // Windows Tauri tests need Common Controls v6.
    if std::env::var("TARGET").unwrap().ends_with("windows-msvc") {
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTDEPENDENCY:type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'");
    }
}
