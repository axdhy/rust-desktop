//! Build-time guard. Cargo has already resolved its graph at this point, so
//! only the outer build command may sync sources and change the lockfile.
use std::{env, path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn track(dir: &Path, name: &str) {
    if let Some(path) = git(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-path", name],
    ) {
        if Path::new(&path).exists() {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}

pub fn check(version: &str) {
    assert_eq!(
        version,
        env!("CARGO_PKG_VERSION"),
        "inconsistent rust-desktop snapshot"
    );
    let dir = env::current_dir().unwrap();
    if !dir.ends_with("vendor/rust-desktop") {
        return;
    }
    println!("cargo:rerun-if-env-changed=RUST_DESKTOP_FROZEN");
    if env::var("RUST_DESKTOP_FROZEN").as_deref() == Ok("1") {
        return;
    }
    println!("cargo:rerun-if-env-changed=RUST_DESKTOP_SOURCE");
    track(&dir, "config");
    let source = env::var("RUST_DESKTOP_SOURCE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| git(&dir, &["config", "--local", "--get", "rustDesktop.source"]));
    let Some(source) = source else { return };
    let source = Path::new(&source);
    assert!(
        source.is_absolute() && source.join(".git").exists(),
        "invalid rustDesktop.source"
    );
    track(source, "HEAD");
    track(source, "packed-refs");
    if let Some(branch) = git(source, &["symbolic-ref", "-q", "HEAD"]) {
        track(source, &branch);
    }
    let manifest =
        git(source, &["show", "HEAD:Cargo.toml"]).expect("cannot read rustDesktop.source HEAD");
    let data: toml::Table = toml::from_str(&manifest).expect("invalid source Cargo.toml");
    let target = data["workspace"]["package"]["version"].as_str().unwrap();
    assert_eq!(
        version, target,
        "run the project release script to sync rust-desktop before invoking Cargo"
    );
}

mod icon;
pub use icon::WindowsIcon;
