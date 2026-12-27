# rust-desktop

[![Windows CI](https://github.com/axdhy/rust-desktop/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/axdhy/rust-desktop/actions/workflows/ci.yml)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-93450a?logo=rust)](Cargo.toml)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri)](https://v2.tauri.app/)
[![MIT 许可证](https://img.shields.io/badge/license-MIT-39764d)](LICENSE)

rust-desktop 是面向 Windows 的 Tauri 2 桌面应用公共库。客户端通过一个 Rust 依赖接入窗口管理和本地数据管理，自行维护业务插件与发布流程。

## 功能

- **窗口管理**：支持悬浮窗、多显示器定位，按需记住多个窗口的尺寸和最大化状态。
- **应用运行**：支持单实例、开机启动和系统托盘。
- **本地数据**：统一应用数据路径，支持 JSON 配置迁移和日志轮转。
- **依赖同步**：将公共库源码快照随客户端提交，其他开发者无需另行下载本仓库即可构建。

## 快速体验

在安装了 Rust stable 和 MSVC 构建工具的 Windows 上，从本仓库根目录运行[配置示例](examples/desktop_config.rs)。

```powershell
cargo run --locked --example desktop_config
```

看到 `Example 配置有效` 表示示例配置通过校验。此命令不会启动图形界面。

## 客户端接入

1. 首次接入前，请先查阅[公共库可配置功能清单](crates/desktop-runtime/options.md)。按客户端实际配置填写当前状态，向用户展示清单并确认要调整的功能。
2. 按[接入指南](crates/desktop-updater/README.md#首次接入)添加依赖并同步源码，再根据用户选择配置[启动入口](docs/api.md#启动入口)。

| 想做什么 | 查看文档 |
| --- | --- |
| 配置应用与窗口行为 | [API 指南](docs/api.md) · [运行时配置](crates/desktop-runtime/README.md) |
| 管理应用数据和配置文件 | [数据与版本](docs/api.md#数据与版本) |
| 构建客户端或更新依赖 | [构建与同步](docs/versioning.md#构建与同步) |

## Windows Debug 自动化

Windows Debug 下，`DesktopConfig::window` 和 `desktop_main!(|app| …)` 创建的默认窗口会自动请求本机 WebView2 调试端口。使用 `desktop_main!(start)` 自行加载 Tauri 自动窗口时，在 `run(context)` 前调用 `DesktopConfig::prepare_context(&mut context)`。已有代理或自定义浏览器参数的自动窗口保留原配置。手动窗口后续调用 `additional_browser_args` 会覆盖调试参数。

**本机其他进程可通过该端口读取页面并操作客户端。** 仅在可信开发环境使用隔离的测试数据。默认访问 http://127.0.0.1:9222/json/list 。日志显示请求的端口，探测到 WebView2 监听之间仍可能发生竞争，连接前请核实监听进程。Release 不编译本库的 CDP 模块，以下配置和自测参数均无法启用它。

启动前设置 PowerShell 环境变量 `$env:RUST_DESKTOP_CDP_PORT = "9527"`，或在创建首个窗口和准备上下文之前调用 `DesktopConfig::cdp_port(std::num::NonZeroU16::new(9527).unwrap())`。该方法仅首次设置成功时返回 true。有效环境变量优先，其次是代码配置，最后用 9222。端口范围为 1–65535，进程内只选一次，冲突时依次尝试后续最多 100 个端口，不超过 65535。全部不可用时跳过端口调试，客户端继续启动。

可选的进程内测试脚本需要在客户端 build.rs 中按 Cargo PROFILE 注册 desktop_debug 条件（参见本库 build.rs），并在创建窗口后调用以下代码。

```rust
#[cfg(all(windows, desktop_debug))]
rust_desktop::cdp::run_if_requested(
    &window,
    include_str!("../tests/smoke.js"),
    rust_desktop::cdp::json!([]),
    std::time::Duration::from_secs(60),
);
```

用 `cargo run -- --cdp-self-test` 启动。脚本示例为 `async () => document.querySelector("main") ? 42 : 11`，业务页面应等待自己的就绪条件。脚本返回 1 至 99 的整数作为进程退出码，调用方只接受约定的成功码。100 表示调度失败，101 表示协议或脚本结果异常，102 表示超时。此参数只触发内嵌脚本，不控制端口。

## 版本与兼容性

兼容的修复和新功能可自动同步，跨主版本升级需要显式确认。升级前请查看[版本规则](docs/versioning.md)和[更新记录](CHANGELOG.md)。

## 参与开发

[开发与测试指南](CONTRIBUTING.md) · [安全反馈](SECURITY.md) · [MIT 许可证](LICENSE)
