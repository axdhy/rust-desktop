# 参与开发

从最新的 `main` 创建 `dev-任务名`。日常改动直接向 `main` 提交 PR。只有需要多人集成时才使用 `feature-任务名`。分支名不加斜杠，以便匹配 `feature*` 保护规则。

## 本地检查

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

- 检查 Windows checks 的结果。目标分支已有 Cargo.toml 时，CI 用 cargo-semver-checks 将公共库与 PR 目标提交比较。初次引入项目时没有比较基线。
- 兼容性工具不能覆盖全部宏行为、配置迁移和运行时变化。变更这些行为时补充测试，在 PR 中说明对旧客户端的影响。
- 变更已发布的客户端快照时，按[版本规则](README.md#版本与兼容性)更新工作区版本、Cargo.lock 和[更新记录](CHANGELOG.md)。只改仓库根目录说明或 CI 无需升级客户端。
- 涉及窗口、托盘或开机启动时，说明在 Windows 上手动验证的步骤及结果。自动测试不会替代这些操作。
