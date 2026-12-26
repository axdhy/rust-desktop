# 客户端 API 指南

客户端只依赖 `rust-desktop`。Rust 代码中使用下划线形式 `rust_desktop`。内部 crate 的实现可能调整，请从公共库导入接口。

## 启动入口

按[首次接入指南](../crates/desktop-updater/README.md#首次接入)同步快照并提交版本记录。保留应用需要的 Tauri、数据库及业务插件。旧客户端迁移时先移除内部库的直接依赖、相关 workspace 成员及重复的插件注册，确认快照没有手工改动后再清理原目录。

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

在 Tauri 的 `setup` 中通过 `desktop.config()` 调用 `window` 和 `install_tray`，也可使用 Tauri 配置中已有的窗口。导航限制由客户端负责。

| 公开入口 | 用途 |
| --- | --- |
| `AppPaths`、`config`、`logger` | 应用数据路径、JSON 配置迁移、日志轮转 |
| `DesktopConfig`、`CompactWindow`、`visible_position` | 窗口、托盘、单实例、悬浮和多屏定位 |
| `Desktop::with_startup_control(true)` | 提供登录启动控制，需显式调用 autostart::set_enabled 才会改变系统设置 |

## 从配置到窗口

1. 用 `DesktopConfig::default()` 获取默认配置。窗口标题和标签不能为空，普通窗口和紧凑窗口的宽高都必须大于零。
2. 需要关闭到托盘时，同时打开 `tray` 和 `close_to_tray`。调用 `Desktop::new(config)` 保存配置，再用 `desktop.config().validate()?` 提前检查。参见[可运行示例](../examples/desktop_config.rs)。
3. 使用 `desktop.builder()?` 创建 Tauri 构建器。它会再次检查配置。应用负责注册自己的命令、安装托盘和处理退出清理。
4. 需要开机启动选项时，在创建构建器前调用 `with_startup_control(true)`。注册控制能力不会替用户开启自启。用户确认后才调用 `autostart::set_enabled`。

更多窗口行为见[运行时说明](../crates/desktop-runtime/README.md)。

## 自定义托盘图标

从 1.1.0 起，客户端可以单独指定任务栏时钟旁的托盘图标。应用程序和窗口图标仍由客户端的 Tauri 配置管理。

开启 `tray` 后，在 Tauri 的 `setup` 中创建主窗口，再选择以下一种方式安装托盘。已有客户端可以保留原来的调用：

```rust
config.install_tray(app)?;
```

如需独立图标，在客户端 Cargo.toml 所在目录下放置 `icons/tray.png`（RGBA 格式的小尺寸 PNG），将上面的调用替换为：

```rust
let icon = tauri::include_image!("icons/tray.png");
config.install_tray_with_icon(app, Some(icon))?;
```

图标在编译时嵌入客户端，修改后需要重新编译。传入 `None` 时沿用默认窗口图标。开启托盘却没有任何图标，或传入的像素数据与尺寸不匹配时，安装会返回错误。关闭托盘时无需提供图标。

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

## 数据与版本

使用 `AppPaths::new(base, id)?` 计算应用路径，调用 `prepare()?` 准备目录。保持应用标识稳定，避免升级后找不到原有配置。可通过 `config()`、`logs()`、`cache()` 和 `data()` 取得各自的路径。

`RUNTIME_VERSION` 是嵌入应用的公共库版本。排查客户端升级问题时，请同时记录客户端版本和这个值。

## 日志轮转

应用启动时调用 `for_exe`，默认写入 EXE 所在目录下的 `logs/app.log`。退出应用后连同 `logs/` 一起移动整个目录，再次启动会继续写入搬迁后的日志。同一目录只供一个记录器独占使用，运行期间请勿改动归档。

```rust
use rust_desktop::logger::{FileLogger, LevelFilter};

let logger = FileLogger::for_exe(LevelFilter::Info)?;
logger.install()?;
```

默认总容量为 100 MB（100,000,000 字节）。仅调整容量可用 `FileLogger::for_exe_with_limit(LevelFilter::Info, 50_000_000)?`。

若安装目录不可写，建议显式使用可写的数据目录，例如 `FileLogger::with_default_limit(paths.logs(), LevelFilter::Info)?`。同时指定目录和容量可用 `FileLogger::new(paths.logs(), LevelFilter::Info, 50_000_000)?`。显式目录保持原位置，切换目录不会自动迁移旧日志。从 1.2.0 起，第三个参数表示总字节数，最低 128。旧调用仍可编译，原来传入的单文件大小会直接成为总预算。

库自动分卷，归档份数不限。当前文件 `app.log` 和所有 `app.log.N`（N 为无前导零的正整数，编号越小越旧）共用预算。请保留这些名称供日志使用。启动和写入时按需从最旧归档开始整份删除，包括旧版 `app.log.1`。缩小预算后若当前文件单独超限，启动时保留能放下的最新 UTF-8 内容，首行可能不完整。单条新记录超过总预算时截断并添加省略号。

## 查询完整签名

在仓库根目录执行 `cargo doc --locked --workspace --all-features --no-deps --open`。也可以从 GitHub Actions 的 Windows CI 运行记录下载 `rust-desktop-docs`，解压后打开 `rust_desktop/index.html`。文档保留 7 天。
