# desktop-runtime

这是 Tauri 2 客户端基座的维护源。项目使用本地源码快照并随应用编译。各应用使用独立的 Tauri identifier 和图标。

## 接入方式

先填写[公共库可配置功能清单](options.md)并请用户选择需要的功能。

1. 在客户端 Cargo.toml 中添加 `rust-desktop = { path = "vendor/rust-desktop" }`。用根目录 desktop.py 同步独立快照，确保版本继承已转换为具体版本。
2. 用 rust_desktop::DesktopConfig::default() 创建配置，或通过 serde_json 读取客户端自己的 JSON。启动时调用 validate()。
3. 用 rust_desktop::Desktop::new(config.clone()).builder()? 开始构建应用，继续注册应用自己的插件、命令、setup 和退出清理。
4. 在 setup 中用 config.window(app, url).build()? 创建窗口，或沿用 Tauri 配置中已有的窗口。窗口 label 必须一致。然后调用 config.install_tray(app)?。
5. 每个需要悬浮的窗口单独持有 CompactWindow，调用 set(window, enabled, config.compact_size()) 切换置顶和恢复。

只需要单实例的应用可以保留默认配置。默认不开启托盘，避免给无托盘应用添加隐藏入口。开启 closeToTray 时必须同时开启 tray。应用退出清理放在 RunEvent::Exit。

配置示例

```json
{
  "title": "Example",
  "label": "main",
  "size": [1100, 740],
  "compactSize": [390, 280],
  "singleInstance": true,
  "tray": true,
  "closeToTray": true,
  "openText": "打开工作区",
  "exitText": "退出",
  "hiddenArg": "--hidden"
}
```

尺寸单位为逻辑像素。应用负责页面来源限制、业务命令、存储、登录和服务进程。不要在库内写入具体项目路径或应用标识。

## 系统集成

多显示器定位和开机启动均由 desktop-runtime 提供。使用 `rust_desktop::visible_position(position, size, origin, work_area)` 计算可见位置。所有参数使用同一坐标系。

需要开机启动控制时，使用 `Desktop::new(config).with_startup_control(true).builder()?`，再由应用调用 `rust_desktop::autostart::enabled` 或 `set_enabled`。注册本身不改变系统设置。
