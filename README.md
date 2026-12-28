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

Windows Debug 默认请求本机 WebView2 调试端口，Release 不包含此功能。**本机其他进程可操作页面，请只在可信环境使用隔离数据。** 详见[端口配置、自测与安全退出](docs/debug.md)。

## 版本与兼容性

兼容的修复和新功能可自动同步，跨主版本升级需要显式确认。升级前请查看[版本规则](docs/versioning.md)和[更新记录](CHANGELOG.md)。

## 参与开发

[开发与测试指南](CONTRIBUTING.md) · [安全反馈](SECURITY.md) · [MIT 许可证](LICENSE)
