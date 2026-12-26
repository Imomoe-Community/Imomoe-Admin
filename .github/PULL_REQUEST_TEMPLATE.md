## Summary / 变更概述

<!-- Briefly describe what this PR changes and why / 简要概括本次 Pull Request 解决的问题或实现的功能 -->

## Change Type / 变更类型

- [ ] Bug fix / Bug 修复
- [ ] New feature / 新功能
- [ ] Config or docs / 配置或文档优化
- [ ] Refactor or performance / 重构或性能改进
- [ ] CI / tooling / CI 或工具链维护

## Verification / 验证清单

- [ ] `cargo fmt --all -- --check` passed
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings` passed
- [ ] `cargo test --workspace --locked` passed
- [ ] `cargo run --locked -p imomoe-admin-plugin --example menu_schema -- --check` passed
- [ ] `pwsh -File ./scripts/validate-config.ps1` passed
- [ ] `cargo build --release --workspace --locked` passed
- [ ] Server or human acceptance verified (if runtime behavior changed / 若涉及行为变更)

## Related Issue / 关联 Issue

Closes #
