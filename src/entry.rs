use serde_json::Value;

pub fn check_version(record: &str, config: &str, package_version: &str) {
    let record: Value = serde_json::from_str(record).expect("desktop-version.json");
    let config: Value = serde_json::from_str(config).expect("tauri.conf.json");
    assert_eq!(record["version"], package_version);
    assert_eq!(record["version"], config["version"]);
    assert_eq!(record["runtimeVersion"], crate::RUNTIME_VERSION);
}

/// Define a client entry point. Version queries run before any application services.
#[macro_export]
macro_rules! desktop_main {
    (|$app:ident| $body:expr) => {
        $crate::desktop_main!(single_instance = true, |$app| $body);
    };
    (single_instance = $single:expr, |$app:ident| $body:expr) => {
        $crate::desktop_main!(single_instance = $single, remember_size = false, |$app| $body);
    };
    (remember_size = $remember:expr, |$app:ident| $body:expr) => {
        $crate::desktop_main!(single_instance = true, remember_size = $remember, |$app| $body);
    };
    (single_instance = $single:expr, remember_size = $remember:expr, |$app:ident| $body:expr) => {
        $crate::desktop_main!(@entry {
            let mut context = tauri::generate_context!();
            $crate::DesktopConfig::prepare_context(&mut context);
            let $app = $crate::Desktop::new($crate::DesktopConfig {
                title: context.package_info().name.clone(),
                single_instance: $single,
                remember_size: $remember,
                ..Default::default()
            }).builder().expect("Invalid desktop configuration");
            ($body).run(context).expect("Failed to start desktop client");
        });
    };
    ($start:path) => {
        $crate::desktop_main!(@entry { $start() });
    };
    (@entry $start:block) => {
        const DESKTOP_VERSION: &str =
            include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/desktop-version.json"));

        #[test]
        fn desktop_version_matches_build() {
            $crate::check_version(
                DESKTOP_VERSION,
                include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json")),
                env!("CARGO_PKG_VERSION"),
            );
        }

        fn main() {
            if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
                println!("{}", DESKTOP_VERSION.trim());
                return;
            }
            $start
        }
    };
}
