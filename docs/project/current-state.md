---
summary: 记录 ManaKit M0–M3 全部里程碑结项基线、零依赖 Rust CLI / Vault 引擎 / 双宿主适配包能力与验证入口。
read_when:
  - 了解 ManaKit 当前已交付的全部能力与安全边界结论
  - 查找当前仓库已确认的文档检查、Rust 构建、Vault 校验与适配器诊断命令入口
  - 后续迭代或跨仓联调前核对项目基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M0`–`M3` 已全部完成（零依赖 Rust `manakit` CLI、版本化规范包、双模 `00~99` Vault 引擎、`manakit hook-guard`、嵌入式 `adapters/{codex,agy}/` 与 `manakit attach / adapter install / adapter doctor` 全部落地并通过验证）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经交叉审查后合入）。
- **开源/源码可用协议**：`MIT + NO CLAUDE License (MITNC-1.0)`（`Cargo.toml` 已声明 `license-file = "LICENSE"` 且无 `license = ...`，零外部 crate 依赖）。

## 阶段焦点

- 保持 `ManaKit` 与 `WorKernel` 跨仓双宿主端到端联调契约同步，持续维护零依赖、零漂移与 `MITNC-1.0` 合规红线。

## 未决决策与已知风险

- **保守准入原则**：`manakit adapter doctor` 对当前 `AGY 1.6.1` 与 `Codex CLI 0.174.0` 如实汇报 `native_tamed_admitted: false` 及 `track_a_mode: "workernel_managed"`，直至宿主原生钩子运行期 Fail-Closed 全条件正向证实。
- **真实用户 Vault 与隐私库保护**：`/Users/masterbee/Services/Google Drive/Mirrors/hive` 仅只读参考；`local_private_vault_path` 默认 `~/Documents/CoCo/Vault` 且按需惰性创建，平时绝不预建。

## 验证入口

- 文档防漂移检查：`managit check` 与 `cargo run -- check`
- 格式化、静态检查与测试：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`
- Vault 校验基准：`cargo run -- vault check --root /Users/masterbee/Codesktop/CoCo/kickoff/vault-reference --strict`

## 下一步建议阅读

- 即时接手与总结：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与红测门禁：[项目路线图](roadmap.md)
- 已生效规格：[cli-core-migration.md](../specs/official/cli-core-migration.md)、[versioned-conventions.md](../specs/official/versioned-conventions.md)、[dual-mode-vault.md](../specs/official/dual-mode-vault.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)、[adapter-installer.md](../specs/official/adapter-installer.md)
