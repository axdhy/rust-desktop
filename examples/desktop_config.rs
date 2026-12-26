use rust_desktop::{Desktop, DesktopConfig};

fn main() -> std::io::Result<()> {
    let config = DesktopConfig {
        title: "Example".into(),
        tray: true,
        close_to_tray: true,
        ..Default::default()
    };
    let desktop = Desktop::new(config);
    // 只校验配置，不启动事件循环，也不修改用户的系统设置。
    desktop.config().validate()?;
    println!("{} 配置有效", desktop.config().title);
    Ok(())
}
