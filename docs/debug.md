# Windows Debug 自动化

Windows Debug 下，`DesktopConfig::window` 和 `desktop_main!(|app| …)` 创建的默认窗口会自动请求本机 WebView2 调试端口。使用 `desktop_main!(start)` 自行加载 Tauri 自动窗口时，在 `run(context)` 前调用 `DesktopConfig::prepare_context(&mut context)`。已有代理或自定义浏览器参数的自动窗口保留原配置。手动窗口后续调用 `additional_browser_args` 会覆盖调试参数。

**本机其他进程可通过该端口读取页面并操作客户端。** 仅在可信开发环境使用隔离的测试数据。默认访问 http://127.0.0.1:9222/json/list 。日志显示请求的端口，探测到 WebView2 监听之间仍可能发生竞争，连接前请核实监听进程。Release 不编译本库的 CDP 模块，以下配置和自测参数均无法启用它。

## 调试端口

启动前设置 PowerShell 环境变量 `$env:RUST_DESKTOP_CDP_PORT = "9527"`，或在创建首个窗口和准备上下文之前调用 `DesktopConfig::cdp_port(std::num::NonZeroU16::new(9527).unwrap())`。该方法仅首次设置成功时返回 true。有效环境变量优先，其次是代码配置，最后用 9222。端口范围为 1–65535，进程内只选一次，冲突时依次尝试后续最多 100 个端口，不超过 65535。全部不可用时跳过端口调试，客户端继续启动。

## 可选命令接入

自测和安全退出都需要在客户端 `build.rs` 中按 Cargo `PROFILE` 注册 `desktop_debug` 条件，参见[本库构建脚本](../build.rs)。两项功能可独立接入。

### 进程内自测

创建窗口后调用：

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

### Debug 安全退出

默认不注册。仅在 `#[cfg(all(windows, desktop_debug))]` 分支的 `tauri::generate_handler!` 中追加 `rust_desktop::cdp::request_debug_exit`，保留原有命令。仅接受标签为 `main`、来源为 `http://tauri.localhost` 或 `https://tauri.localhost` 的窗口。

主页面提供同步检查，将示例函数替换为客户端实际状态查询：

```js
window.__rustDesktopExitBlocker = () => {
  if (!isReady()) return '未就绪'
  if (isSyncing()) return '正在同步'
  if (hasDraft()) return '存在未保存草稿'
  return null
}
```

通过 CDP 的 `Runtime.evaluate` 调用页面暴露的 `@tauri-apps/api/core` 的 `invoke('request_debug_exit')`（启用全局 API 时用 `window.__TAURI__.core.invoke('request_debug_exit')`），设置 `awaitPromise: true`。只有同步返回 `null` 才请求 Tauri 正常退出（码 0）。字符串作为拒绝原因返回；检查缺失、抛错、异步返回、其他值或等待超过 3 秒均拒绝。退出可能先断开 CDP，须核对进程退出码，不能将断连视为成功或强制结束进程。
