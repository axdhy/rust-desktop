# 构建时检查公共库

[rust-desktop 源码](https://github.com/axdhy/rust-desktop) · [语义化版本与兼容性](https://github.com/axdhy/rust-desktop#版本与兼容性)

## 首次接入

先按[公共库可配置功能清单](../desktop-runtime/options.md)核对客户端现状并请用户选择。首次同步成功后也会打印清单模板，命令不会等待输入或自动更改功能开关。

以下示例适用于 Windows PowerShell 和 Tauri 2。先安装 Rust、Git、项目所需构建工具。首次获取快照或启用本机同步还需 Python 3.11 以上，确保 py -3 指向可用版本。客户端目录指同时包含 Cargo.toml 和 tauri.conf.json 的目录，例如 src-tauri。

1. 在客户端 Cargo.toml 的 [package] 中显式填写三段式 version，确保与 tauri.conf.json 的 version 一致，并设置 productName。在 [dependencies] 添加以下依赖。

```toml
rust-desktop = { path = "vendor/rust-desktop" }
```

2. 从客户端目录执行以下命令。源码仓库需有完整 Git 历史和已提交的公共库版本。首次安装会创建快照、版本记录并刷新锁文件。

```powershell
$source = (Resolve-Path -LiteralPath (Read-Host '公共库源码目录')).Path
py -3 -B (Join-Path $source 'desktop.py') sync $PWD.Path
if ($LASTEXITCODE) { throw 'Snapshot sync failed' }
```

3. 在应用入口使用 [desktop_main! 和窗口配置](../../README.md)。将 vendor/rust-desktop、desktop-version.json、Cargo.toml、Cargo.lock、tauri.conf.json 一起纳入客户端版本控制。保留快照内的 REVISION。首次接入后，其他开发者使用已提交的快照即可构建。

## 添加项目构建入口

将以下内容保存到客户端目录的 build.ps1。公共入口在 Cargo 解析依赖之前准备快照，验证冻结模式，并在结束时还原环境变量。构建失败时项目应抛出错误。公共库不会安装前端依赖、选择构建产物或覆盖发布目录。

```powershell
[CmdletBinding(DefaultParameterSetName='Normal')]
param(
    [Parameter(ParameterSetName='Frozen')][switch]$Frozen,
    [Parameter(ParameterSetName='Major')][switch]$AllowMajor
)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    & './vendor/rust-desktop/crates/desktop-updater/release.ps1' @PSBoundParameters -Build {
        cargo build --release --locked
        if ($LASTEXITCODE) { throw 'Build failed' }
    }
} finally {
    Pop-Location
}
```

如果入口放在前端根目录，改用 ./src-tauri/vendor/rust-desktop/crates/desktop-updater/release.ps1，并把回调内容换成项目自己的构建命令，例如 npm.cmd run tauri build 和对应的退出码检查。已有构建系统只需准备依赖时，可在启动 Cargo 之前单独调用快照里的 prepare.ps1。两个入口都从脚本所在的 vendor/rust-desktop 定位客户端，不依赖调用者的工作目录。

| 命令 | 行为 |
| --- | --- |
| `.\build.ps1` | 默认 Release 构建，同一主版本下同步更高的次版本或补丁版本 |
| `.\build.ps1 -Frozen` | 不访问外部源码目录，要求项目 Git 中的 vendor/rust-desktop、desktop-version.json 和 Cargo.lock 已提交且无改动 |
| `.\build.ps1 -AllowMajor` | 在完成兼容性评估后，明确允许本次跨主版本升级 |

冻结范围是公共库快照和客户端依赖锁文件。不会重置业务代码、强制离线或禁止更新编译产物。首次编译仍需准备依赖。两个选项互斥。

## 默认使用仓库快照

构建使用 vendor/rust-desktop 及锁文件。普通克隆没有外部源码地址，构建不调用公共库的 Python 工具。通过 Git 获取新版快照后，下次构建使用提交中的版本，不额外递增客户端版本。

## 可选的本机源码地址

在客户端仓库执行 `git config --local rustDesktop.source "$source"`。仅对当前仓库生效，不随代码提交。也可通过 RUST_DESKTOP_SOURCE 环境变量临时覆盖。仅使用可信的本地源码仓库，维护脚本需要 Python 3.11+ 和 Git 历史记录。用 `git config --local --unset rustDesktop.source` 清除项目配置。

构建入口先读取源码仓库已提交的 HEAD，与客户端记录比较。版本更高时同步快照、刷新 Cargo.lock、增加一次客户端补丁版本；同版重建不重复递增。配置错误、降级、同版代码漂移或修改冲突会停止构建。直接运行 cargo build 时 Cargo 已解析依赖，若版本不匹配会提示使用项目构建入口，避免在编译过程中改写依赖。

## 接入日志

按[日志轮转示例](../../docs/api.md#日志轮转)初始化 `FileLogger`。默认写入 EXE 同级的 `logs/`，总容量默认 100 MB，可按需设置总字节数，分卷和旧归档清理由公共库负责。

## 异常处理

找不到客户端文件时核对快照位置和清单。版本冲突或本地修改时先比对差异，保留未提交工作。已有 REVISION 必须能在源码仓库中解析，找不到对应提交时同步停止，不猜测基线。只有未记录旧版本来源的首次迁移才使用 --base 指定已核实的旧提交。禁止手动伪造 REVISION。需要暂时保持原版时使用已提交且干净的冻结快照。

## Windows Debug 图标

先完成首次同步。已有客户端只升级快照会保持原行为。要启用右下角红底白 D，在客户端 Cargo.toml 的 `[build-dependencies]` 中保留 tauri-build 并添加以下依赖。

```toml
desktop-updater = { path = "vendor/rust-desktop/crates/desktop-updater" }
```

在客户端 build.rs 中将原来的 `tauri_build::build()` 替换为以下调用。路径填客户端原先用于 Windows EXE 的 ICO。已有自定义 Attributes 时保留其他设置，只更新 window_icon_path。

```rust
fn main() {
    let icon = desktop_updater::WindowsIcon::default()
        .prepare("icons/icon.ico")
        .expect("prepare Windows icon");
    let windows = tauri_build::WindowsAttributes::new().window_icon_path(icon);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("build Tauri resources");
}
```

隐藏时将 `WindowsIcon::default()` 换成 `WindowsIcon { debug_corner: false }` 并重新构建。只有目标为 Windows 且 Cargo PROFILE 为 debug 时才会在 OUT_DIR 写入多尺寸 ICO。Release 直接使用原路径。请勿提交构建产物。

本仓库验证的 Tauri 2.13.1 从 EXE 资源加载默认窗口图标。使用默认窗口、任务栏图标和 `install_tray` 即可共用包角。旧版若仍从源文件加载窗口图标，请同步升级 tauri 和 tauri-macros、tauri-codegen。显式设置的窗口或托盘图标优先，需统一显示时移除覆盖，包括旧的调试图标代码。每次 prepare 在 Debug 下使用同一个输出路径，请为主图标调用一次。

验证时分别运行默认 Debug、关闭包角的 Debug 和 Release，检查 EXE、窗口、任务栏及已启用的托盘。仅第一组应在右下角显示红底白 D。

## 运行依赖

在项目中维护 JSON 清单，使用 Python 3.12 执行以下命令。默认只部署 default 组。重复传入 --group 可合并多个组，每次部署会替换整个专用目录，请将账号、配置和缓存放在目录之外。

~~~sh
python runtime_deps.py manifest.json target/runtime --cache cache/sha256
~~~

~~~json
{"schema":1,"packages":[{"name":"example","version":"1.0","url":"https://example.org/archive.zip","mirrors":[],"sha256":"替换为固定内容的64位小写十六进制摘要","format":"zip","target":"bin","files":{"dist/example":"example"},"group":"default"}]}
~~~

zip 省略 files 时解压全部文件。file 直接保存到 target 指定的相对文件名。清单顶层 overlays 可将已部署的相对文件名映射到替换用的 UTF-8 文本。仅使用可信清单和本地目录。--offline 禁止联网，--check 仅按本地回执检查完整性，失败后重新执行部署命令修复。下载依次尝试主地址和镜像，校验后缓存。暂存校验通过后才替换，替换失败恢复原目录。异常中断留下 .previous 时先人工核对并恢复旧目录。
