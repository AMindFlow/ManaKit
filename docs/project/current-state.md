---
summary: 记录 ManaKit 当前所处里程碑（M3，M0–M2 已完成）、零依赖 Rust CLI 与双模 Vault 引擎基线及验证入口。
read_when:
  - 了解 ManaKit 当前所处阶段、M1/M2 已交付 CLI 与 Vault 能力或阶段性风险
  - 查找当前仓库已确认的文档检查、Rust 构建或测试命令入口
  - 阶段或里程碑切换后同步更新项目现状基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M3` — 双宿主 `Codex` + `AGY` 适配包与联调（`M0`、`M1`、`M2` 均已完成；零依赖 Rust `manakit` CLI 与双模 `00~99` Vault 引擎 `manakit vault init/check` 已落地）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经交叉审查后合入）。
- **开源/源码可用协议**：`MIT + NO CLAUDE License (MITNC-1.0)`（`Cargo.toml` 已声明 `license-file = "LICENSE"` 且无 `license = ...`，零外部 crate 依赖）。

## 阶段焦点

- 依据 [harness-taming-hooks.md](../specs/spike/harness-taming-hooks.md) 与 [adapter-installer.md](../specs/spike/adapter-installer.md) 实现 `manakit hook-guard`、嵌入式 `adapters/{codex,agy}/` 与 `manakit attach / adapter install / adapter doctor`。

## 未决决策与已知风险

- **双宿主动态 Hook 门禁**：`AGY 1.6.1` 与 `Codex CLI 0.174.0` 运行期动态验真留待 `M3` 安装 `manakit hook-guard` 后闭环，在此之前保守保持 `native_tamed_admitted = false`。
- **真实用户 Vault 与隐私库保护**：`/Users/masterbee/Services/Google Drive/Mirrors/hive` 仅只读参考；`local_private_vault_path` 默认 `~/Documents/CoCo/Vault` 且按需惰性创建，平时绝不预建。

## 验证入口

- 文档防漂移检查：`managit check` 与 `cargo run -- check`
- 格式化、静态检查与测试：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`
- Vault 校验基准：`cargo run -- vault check --root /Users/masterbee/Codesktop/CoCo/kickoff/vault-reference --strict`

## 下一步建议阅读

- 即时接手与下一步动作：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与红测门禁：[项目路线图](roadmap.md)
- 已生效规格：[cli-core-migration.md](../specs/official/cli-core-migration.md)、[versioned-conventions.md](../specs/official/versioned-conventions.md)、[dual-mode-vault.md](../specs/official/dual-mode-vault.md)
- M3 冻结规格：[harness-taming-hooks.md](../specs/spike/harness-taming-hooks.md)、[adapter-installer.md](../specs/spike/adapter-installer.md)
