# 参与开发

从最新的 `main` 创建 `dev-任务名`。日常改动直接向 `main` 提交 PR。只有需要多人集成时才使用 `feature-任务名`。分支名不加斜杠，以便匹配 `feature*` 保护规则。

`main` 和 `feature*` 只接受 PR 合并，禁止强推和删除。[Windows CI](.github/workflows/ci.yml) 在向这些分支提交或更新 PR 时运行，合并后再次检查。直接推送到 `dev*` 不触发检查。README 徽章显示 `main` 的结果。

## 本地检查

在仓库根目录用 Windows PowerShell 执行 `.\build.ps1` 可构建公共库。要验证托盘配置的错误处理，可临时将[示例](examples/desktop_config.rs)的 `tray` 改为 `false`，保留 `close_to_tray: true`，运行示例应返回配置错误。

在 Windows 上安装 Visual Studio C++ 构建工具、Windows SDK、Rust stable（MSVC）和 Python 3.12。首次使用时运行 `rustup component add --toolchain stable rustfmt clippy`。

在仓库根目录逐条执行，任一命令失败时先处理该错误。

```powershell
py -3.12 -B -m unittest test_desktop
cargo +stable fmt --all -- --check
cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo +stable test --locked --workspace --all-features
cargo +stable run --locked --example desktop_config
cargo +stable doc --locked --workspace --all-features --no-deps
```

CI 会把文档警告视为错误。需要复现时，在新的 PowerShell 窗口先运行 `$env:RUSTDOCFLAGS = '-D warnings'`，再执行文档命令。

## 合并前

- 新增、调整或移除客户端可配置功能时，在同一个 PR 中同步更新[公共库可配置功能清单](crates/desktop-runtime/options.md)，核对默认状态和可选项。优先补充已有功能行，例如托盘图标和菜单文案归入“系统托盘”，只有独立功能才新增一行。
- 检查 Windows checks 的结果。目标分支已有 Cargo.toml 时，CI 用 cargo-semver-checks 将公共库与 PR 目标提交比较。初次引入项目时没有比较基线。
- 兼容性工具不能覆盖全部宏行为、配置迁移和运行时变化。变更这些行为时补充测试，在 PR 中说明对旧客户端的影响。
- 变更已发布的客户端快照时，按[版本规则](docs/versioning.md)更新工作区版本、Cargo.lock 和[更新记录](CHANGELOG.md)。只改仓库根目录说明或 CI 无需升级客户端。
- 涉及窗口、托盘或开机启动时，说明在 Windows 上手动验证的步骤及结果。自动测试不会替代这些操作。
