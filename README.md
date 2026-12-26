# rust-desktop

[![Windows CI](https://github.com/axdhy/rust-desktop/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/axdhy/rust-desktop/actions/workflows/ci.yml)
[![Rust 2021](https://img.shields.io/badge/Rust-2021-93450a?logo=rust)](Cargo.toml)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?logo=tauri)](https://v2.tauri.app/)
[![MIT 许可证](https://img.shields.io/badge/license-MIT-39764d)](LICENSE)

面向 Rust 与 Tauri 2 的 Windows 桌面公共库。应用通过一个依赖使用窗口、托盘、单实例、路径、日志和配置管理。库的三个内部 crate 共用一个版本。

[API 指南](docs/api.md) · [客户端同步](crates/desktop-updater/README.md) · [参与开发](CONTRIBUTING.md) · [更新记录](CHANGELOG.md) · [安全反馈](SECURITY.md)

## 快速体验

在安装了 Rust stable 和 MSVC 构建工具的 Windows 上，打开仓库根目录运行以下命令。系统托盘是任务栏时钟旁显示应用图标的区域。示例只检查「点击 × 后隐藏到托盘」的设置是否有效，不会打开窗口或创建托盘图标。

```powershell
cargo run --locked --example desktop_config
```

看到 `Example 配置有效` 表示校验通过。可在[示例源码](examples/desktop_config.rs)里把 `tray` 改成 `false`，观察启用关闭到托盘却没有托盘时的错误。使用 Windows PowerShell 执行 `.\build.ps1` 可构建公共库。

## 版本与兼容性

首个正式版本为 1.0.0。遵循[语义化版本 2.0.0](https://semver.org/lang/zh-CN/)。版本格式为 `MAJOR.MINOR.PATCH`。稳定版的兼容性承诺覆盖公开 Rust API、入口宏、构建参数和已记录的配置格式。

| 变动 | 示例 | 默认处理 |
| --- | --- | --- |
| 补丁版本 | 1.0.0 → 1.0.1 | 向后兼容的问题修复，自动同步 |
| 次版本 | 1.0.1 → 1.1.0 | 新增兼容功能或标记旧接口已弃用，自动同步 |
| 主版本 | 1.1.0 → 2.0.0 | 存在不兼容的公开接口变化，停止同步并提示评估迁移 |

检查变更和迁移说明后，显式执行 `.\build.ps1 -AllowMajor`。批准只作用于本次命令。需要保留旧版时用 `.\build.ps1 -Frozen`。不允许自动降级或用相同版本覆盖不同源码。本工具只接受三段式正式版本。

客户端拥有独立版本，基座升级时客户端补丁号只增加一次。已发布版本的代码不可原地替换，修复应发布新版本。

## 客户端接入

正式构建支持[本地源码与项目 Git 两种更新来源](crates/desktop-updater/README.md)。

客户端只声明一个公共库依赖。按应用本身的需要保留 Tauri、数据库、业务插件等依赖。

```toml
[dependencies]
rust-desktop = { path = "vendor/rust-desktop" }
```

在公共库根目录运行 `py -3.12 desktop.py sync <客户端目录>`，将完整源码快照和客户端版本记录一起纳入版本控制。普通构建无需公共库维护目录。旧客户端迁移时先移除内部库的直接依赖、相关 workspace 成员及重复的插件注册。确认快照无手改后再清理原目录。

常规客户端由公共入口创建窗口构建器并运行 Tauri。默认单实例，允许多开时在闭包前加 `single_instance = false,`。需要自己控制事件循环时用 `rust_desktop::desktop_main!(start);`，在 `fn start()` 中保留启动逻辑。两种方式都提供 `--version` 和版本一致性测试，版本文件和 Tauri 配置位于客户端 Cargo.toml 同级。

```rust
rust_desktop::desktop_main!(|app| app.invoke_handler(tauri::generate_handler![report]));
```

自定义托盘时可以直接配置构建器。

```rust
use rust_desktop::{Desktop, DesktopConfig};

let config = DesktopConfig {
    title: "Example".into(),
    tray: true,
    close_to_tray: true,
    ..Default::default()
};
let desktop = Desktop::new(config);
let builder = desktop.builder()?;
```

在 Tauri setup 内通过 `desktop.config()` 使用 window 和 install_tray。也可保留应用自己的 Tauri 窗口配置。注册应用命令、导航限制和退出清理仍由客户端负责。

默认使用客户端的窗口图标作为托盘图标。需要单独的托盘图标时，见[自定义托盘图标](docs/api.md#自定义托盘图标)。

| 公开入口 | 用途 |
| --- | --- |
| `AppPaths`、`config`、`logger` | 应用数据路径、JSON 配置迁移、日志轮转 |
| `DesktopConfig`、`CompactWindow`、`visible_position` | 窗口、托盘、单实例、悬浮和多屏定位 |
| `Desktop::with_startup_control(true)` | 提供登录启动控制，需显式调用 autostart::set_enabled 才会改变系统设置 |

## 记住主窗口尺寸

默认关闭。使用 `DesktopConfig { remember_size: true, ..Default::default() }` 创建桌面构建器，或使用 `rust_desktop::desktop_main!(remember_size = true, |app| app)`。允许多开时把 `single_instance = false,` 放在开关前。JSON 字段为 `rememberSize`。

首次启动或记录无效时使用原窗口配置。调整窗口后关闭或从托盘退出，下次启动恢复普通窗口的逻辑尺寸和最大化状态，尺寸按当前屏幕工作区限制。最小化、全屏及公共库悬浮模式不会覆盖普通尺寸。记录使用独立的版本化文件 `app_data_dir()/window-state.json`，多实例以最后保存为准。

多窗口应用保持 `remember_size` 关闭，在 Tauri 构建器上一次注册需要记忆的窗口。不要重复注册插件。

```rust
let builder = desktop.builder()?.plugin(rust_desktop::remember_windows(vec![
    "main".into(), "settings".into(),
]));
```

标识 `main` 沿用原文件，其他标识使用 UTF-8 字节的十六进制后缀。未选中的窗口不记录。读取失败、版本不兼容或记录损坏时跳过该窗口本次恢复及写入，检查文件后重新启动。重复退出事件不会重写未变化的状态。

## 构建与同步

客户端负责实际构建、安装包、签名和发布。公共库只准备单个客户端的依赖快照、检查版本并调用项目提供的构建入口。完整步骤见[客户端接入指南](crates/desktop-updater/README.md)。

在公共库根目录运行 `py -3.12 -B desktop.py status <客户端目录>` 查看同步需求，退出码 0 表示一致，1 表示需要同步，2 表示检查失败。`sync` 只同步依赖和版本记录。公共库在根 Cargo.toml 的 [workspace.package] 中统一声明版本，修改后同时更新 Cargo.lock。提交版本更改后客户端才会读到新版。

## 开发与检查

日常开发从 `main` 拉出 `dev-任务名`，完成后直接向 `main` 提交 PR。多人集成时可使用 `feature*` 分支。`main` 和 `feature*` 只接受 PR 合并，禁止强推和删除。

[Windows CI](.github/workflows/ci.yml) 在提交或更新目标为 `main`、`feature*` 的 PR 时运行，合并后再次检查目标分支。直接推送到 `dev*` 不触发检查。顶部徽章显示 `main` 的检查结果。

提交前可按[开发指南](CONTRIBUTING.md)在本机运行检查。CI 还会生成可下载的 API 文档，并在目标分支已有 Rust 项目时检查公开接口兼容性。
