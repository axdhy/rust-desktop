# 客户端 API 指南

客户端只依赖 `rust-desktop`。Rust 代码中使用下划线形式 `rust_desktop`。内部 crate 的实现可能调整，请从公共库导入接口。

## 从配置到窗口

1. 用 `DesktopConfig::default()` 获取默认配置。窗口标题和标签不能为空，普通窗口和紧凑窗口的宽高都必须大于零。
2. 需要关闭到托盘时，同时打开 `tray` 和 `close_to_tray`。调用 `Desktop::new(config)` 保存配置，再用 `desktop.config().validate()?` 提前检查。参见[可运行示例](../examples/desktop_config.rs)。
3. 使用 `desktop.builder()?` 创建 Tauri 构建器。它会再次检查配置。应用负责注册自己的命令、安装托盘和处理退出清理。常规入口可直接使用 [desktop_main!](../README.md#客户端接入)。
4. 需要开机启动选项时，在创建构建器前调用 `with_startup_control(true)`。注册控制能力不会替用户开启自启。用户确认后才调用 `autostart::set_enabled`。

更多窗口行为见[运行时说明](../crates/desktop-runtime/README.md)。

## 数据与版本

使用 `AppPaths::new(base, id)?` 计算应用路径，调用 `prepare()?` 准备目录。保持应用标识稳定，避免升级后找不到原有配置。可通过 `config()`、`logs()`、`cache()` 和 `data()` 取得各自的路径。

`RUNTIME_VERSION` 是嵌入应用的公共库版本。排查客户端升级问题时，请同时记录客户端版本和这个值。

## 查询完整签名

在仓库根目录执行 `cargo doc --locked --workspace --all-features --no-deps --open`。也可以从 GitHub Actions 的 Windows CI 运行记录下载 `rust-desktop-docs`，解压后打开 `rust_desktop/index.html`。文档保留 7 天。
