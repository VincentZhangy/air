---
name: arch-check
description: 验证 crate 依赖方向是否符合 docs/architecture.md 中定义的架构边界规则。在修改 Cargo.toml 依赖或新增 crate 间引用时使用。
---

检查 workspace 中各 crate 的依赖关系是否符合 `docs/architecture.md` 定义的允许方向。

## 允许的依赖方向

- `air-desktop` -> `air-app` + `air-ui` + `air-platform` + `air-telemetry`
- `air-ui` -> `air-app` + `air-config` + `air-mihomo` + `air-settings`
- `air-app` -> `air-mihomo` + `air-storage` + `air-config` + `air-platform` + `air-settings` + `air-telemetry`
- `air-mihomo` -> `air-config` + `air-platform` + `air-telemetry` + `air-error`
- `air-storage` -> `air-config` + `air-mihomo` + `air-settings` + `air-error`
- `air-config` -> `air-error` + `air-telemetry`
- `air-platform` -> `air-error` + `air-telemetry`
- `air-settings` -> `air-error`
- `air-telemetry` -> `air-error`

## 禁止方向

- `air-app` 不得依赖 `air-ui`
- `air-config` 不得依赖 `air-storage` 或 `air-platform`
- `air-mihomo` 不得依赖 `air-storage`
- `air-storage`、`air-mihomo`、`air-platform` 不得依赖 `air-ui`
- `air-ui` 生产代码不得依赖 `air-storage`

## 检查方法

1. 读取每个 crate 的 `Cargo.toml` 中 `[dependencies]` 部分
2. 对照上述允许/禁止方向逐条验证
3. 报告任何违规依赖，说明哪个 crate 引入了不应有的依赖
