---
name: verify
description: 在提交前验证代码变更是否通过格式化、编译和测试。用于确认改动没有破坏构建或已有测试。
---

在标记任务完成或提交代码前，按顺序执行以下检查：

1. **格式化检查**：`cargo fmt --check`
2. **编译检查**：`cargo check`
3. **Lint 检查**：`cargo clippy --all-targets --all-features`
4. **测试**：`cargo test`

如果任何步骤失败，分析错误输出并修复问题，然后重新运行完整检查链。

如果只需要验证特定 crate，可使用 `-p` 参数限定范围，例如：`cargo check -p air-config`。
