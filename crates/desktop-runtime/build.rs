fn main() {
    println!("cargo:rustc-check-cfg=cfg(desktop_debug)");
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        println!("cargo:rustc-cfg=desktop_debug");
    }
}
