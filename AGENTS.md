# AGENTS.md

本文档面向后续维护本项目的 AI 开发代理。开始编码前必须先阅读本文件，以及 `.codex/project_tasks_summary.md` 和与本次改动相关的 `.codex/*.md` 流程文档。如果文档和源码不一致，以当前源码为准，并在相关 `.codex` 文档中补齐差异。

## 项目定位

跨平台 mihomo 可视化管理器。Rust 2024 edition + GPUI（Zed 源码）+ gpui-component（longbridge 源码）+ mihomo 外部进程 + QuickJS 覆写脚本。

## GUI 依赖策略

`gpui` / `gpui_platform` 使用 Zed 官方仓库，`gpui-component` 使用 longbridge 官方仓库。**不要从 crates.io 引入 GPUI 相关依赖。** 首次接入或升级时必须拉取最新源码，并在 `Cargo.lock` 或 `.codex` 文档中记录实际 commit。`Cargo.toml` 中 `gpui` 不写 `rev`，是为了与 `gpui-component` 的 Zed 来源保持一致，避免 Cargo 解析出两份 GPUI。

当前锁定：`gpui` 解析到 `ee5c7b6d45faeccd40a285be63a853753c91eff0`；`gpui-component` 固定 `196b9259b562c26be97c92f88c798bbeefa9cb3d`。

## 主路径现已具备

GPUI 主窗口、仪表盘、订阅管理、代理组、连接监控、运行态规则、设置、覆写脚本、命令路由、事件总线、快照仓储、后台 Tokio runtime、取消令牌、脱敏错误通知。Windows 下额外有托盘、自启、UAC helper、内核服务。

## 关键约束

- 单配置架构：用户配置 `config/core.common.config.yaml`，运行配置 `config/core.runtime.config.yaml`。**不再有 `ProfileStore`**；`Profiles` 路由只作为配置编辑分支保留且不在侧边栏暴露。
- 配置合并主路径：`CoreConfigStore::merged_runtime_config()` 和 `AppServices::build_effective_runtime_config()`。`crates/air-config/src/merge.rs` 保留较完整流水线但非当前启动主路径。
- `serde_yaml` 规范化输出：**无法保留注释、锚点样式、原始排版。**
- 订阅只接受可解析为 mihomo/Clash YAML；base64 节点订阅转换未实现。
- Windows 是主要支持平台。macOS/Linux 的 TUN 权限、自启、托盘、通知、服务化、打包为降级或 `unsupported`。
- `ConnectionsPageState::fake()`、`ConfigEditorPageState::fake()` 等是测试或后端降级夹具，**生产代码不得重新依赖固定 fake 数据。**
- 系统通知、导入导出/备份恢复、CI 打包发布、README、诊断导出文档仍未补齐。

## crate 边界

```
crates/
  air-desktop/     # 最终 air binary、allocator、mimalloc、构建期 mihomo 下载、Windows 图标资源
  air-app/         # 命令路由、后台 runtime、服务装配、事件、snapshot。不依赖 air-ui
  air-ui/          # GPUI 视图、组件、页面、路由、UI assets、OPTIMIZATION_FOUNDATION.md
  air-mihomo/      # mihomo 检测、进程生命周期、external-controller API、领域模型。不依赖 air-storage
  air-config/      # mihomo YAML 模型、解析、校验、合并、override.js。不依赖 air-storage
  air-storage/     # AppPaths、FileStore、原子写入、配置/订阅/覆写/设置仓储
  air-platform/    # 托盘/自启/服务/UAC/窗口/单实例。平台差异全部集中于此
  air-settings/    # app.config.toml 的纯模型
  air-telemetry/   # tracing、脱敏、日志保留 3 天、内存采样
  air-error/       # 统一 AppError / AppResult
```

依赖方向见 `docs/architecture.md`。UI 资源位于 `crates/air-ui/assets/`；桌面图标源在 `crates/air-desktop/assets/app-icon.png`。

## 编码规范

- 所有新增 Rust 代码必须包含必要且具体的中文注释，解释设计意图、边界条件、平台差异或复杂逻辑，不逐行复述。
- 配置解析必须保留未知字段，避免破坏 mihomo 新版本。
- 文件写入优先使用 `FileStore` 的原子写入和备份策略。
- 密钥、订阅 URL、认证头、代理密码、本地敏感路径必须脱敏。
- 跨平台逻辑通过 `air-platform` 隔离，**不在业务代码中散落 `cfg(target_os)`**。
- UI 层只负责展示和收集输入；配置合并、校验、进程管理、API 请求、订阅下载必须放在 app/mihomo/storage/platform 层。
- 遵守 `crates/air-ui/src/OPTIMIZATION_FOUNDATION.md`：复用 `components/`，使用 gpui-component 控件，4px 栅格，8px 圆角上限，显式滚动条，统一通知入口。
- 所有关键流程必须有详细日志。
- 清理 fake 数据时不要删除测试夹具；应改名 `fake_for_test` 或限制到 `#[cfg(test)]`。

## 命令

```powershell
cargo fmt --check
cargo check
cargo test
cargo run -p air-desktop
cargo build --locked --release -p air-desktop --bin air   # CI 使用的发布构建
$env:AIR_FORCE_MIHOMO_DOWNLOAD = "1"; cargo check         # 强制重下 mihomo/geodata
```

## CI 与发布

GitHub Actions 在 `master` push 时执行 Windows release 构建：`cargo build --locked --release -p air-desktop --bin air`，然后创建 `v{version}` tag 和 GitHub Release，上传 `air-windows-x86_64-v{version}.zip`。PR 触发 `cargo fmt --check` + `cargo check`。

## first build 注意事项

`crates/air-mihomo/build.rs` 从 GitHub latest release 下载当前 target 对应的 mihomo 压缩包和 geodata，缓存到 gitignore 忽略的 `mihomo/` 目录；源码通过 `include_bytes!` 读取，运行时解压到 `cache_dir/core`。`crates/air-desktop/build.rs` 只负责 Windows 可执行文件图标资源（PNG→ICO 转换）。支持 x86_64/aarch64 的 Windows/Linux/macOS；不支持的 target 跳过核心包嵌入。

## 文档规则

- `.codex/project_tasks_summary.md` 是历史任务汇总；`.codex/*_flow.md` 记录当前源码流程，修改相关链路时同步更新。
- 修改任务或流程文档时保留历史事实和源码事实的边界，不要把“预留能力”写成“已完整实现”。

## mihomo 交互原则

- 通过 `docs/mihomo-api.md` 覆盖的接口实现运行态操作。
- 通过 `docs/config.yaml` 建模配置项，保留扩展字段。
- `external-controller` 地址、secret、`SAFE_PATHS` 由配置或运行时装配注入，禁止硬编码。
- 运行态 API 返回的临时状态**不能直接写回用户 YAML**；用户配置、订阅缓存、运行配置、mihomo 当前运行状态在类型和注释上保持边界清晰。
- Windows TUN 场景：GUI 保持普通权限，通过 `platform::core_service` 或 `platform::elevated_process` 处理提权。

## 测试要求

- 配置 YAML 往返必须有单元测试。
- mihomo API 客户端必须有 mock server 或 trait mock 测试。
- 进程管理覆盖命令构建、状态机和失败路径。
- GUI 状态转换至少覆盖纯状态 reducer。
- app command router 的新增命令覆盖成功、失败、取消、核心未运行等路径，验证错误脱敏。
- 修复 bug 必须先补一个能失败的测试或说明无法自动化的原因。
