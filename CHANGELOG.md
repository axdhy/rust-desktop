# 更新记录

## 1.6.0

- 新增可选的[运行依赖部署](crates/desktop-updater/README.md#运行依赖)，支持独立清单、离线校验和修复。

## 1.5.0

- Windows Debug 新增可选的 [CDP 安全退出](docs/debug.md#debug-安全退出)。仅在客户端同步明确允许时请求正常退出。旧客户端无需修改，Release 不包含此命令。

## 1.4.0

- 新增 [Windows Debug 图标](crates/desktop-updater/README.md#windows-debug-图标)。客户端接入构建脚本后默认在右下角显示红底白 D，可配置隐藏。Release 和未接入的客户端保持原样。

## 1.3.0

- Windows Debug 的公共窗口构造方法和 `desktop_main!(|app| …)` 自动窗口默认请求本机 WebView2 调试端口。支持启动时指定端口、冲突顺延和进程内固定脚本。仅在可信环境使用，详见 [Debug 自动化](docs/debug.md)。
- 保留原有 `DesktopConfig` 字段和配置格式。自定义启动函数使用 Tauri 自动窗口时需显式调用 `DesktopConfig::prepare_context`。Release 不编译 CDP 模块。

## 1.2.0

- 新增 `FileLogger::for_exe` 和 `for_exe_with_limit`，启动时定位 EXE 同级的 `logs/`。显式指定目录的调用不受路径变化影响。
- 新增 `FileLogger::with_default_limit`，默认总容量为 100 MB。原 `FileLogger::new` 的第三个参数改为当前日志与全部归档的合计字节上限，旧调用可能保留更少历史。启动时即按预算清理，旧版 `app.log.1` 也计入。

## 1.1.1

- 首次接入时提供按功能汇总的配置清单。首次同步成功后自动打印清单，已有客户端更新时不重复提示，功能配置保持不变。

## 1.1.0

- 新增 `install_tray_with_icon`，允许客户端独立设置托盘图标。原有 `install_tray` 调用和配置格式保持兼容。
- 增加 Windows 自动检查、API 文档构建和客户端配置示例。

## 1.0.0

- 提供统一的 Tauri 2 客户端入口，支持窗口管理、托盘、单实例和开机启动控制。
- 提供应用路径、配置迁移和日志管理。
- 支持从本地或 Git 同步客户端依赖快照，跨主版本升级需要显式确认。
