---
summary: 记录 ManaKit 当前所处里程碑（M1，M0 已完成）、实测宿主 Hook 边界与验证命令入口。
read_when:
  - 了解 ManaKit 当前所处阶段、M0 宿主实测结论或阶段性适配风险
  - 查找当前仓库已确认的文档检查、Rust 构建或测试命令入口
  - 阶段或里程碑切换后同步更新项目现状基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M1` — `manakit` 核心 CLI 迁移与通用规范包（`M0` 宿主 Hook 实测矩阵 [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md) 已晋升 `official/`，`M1` 规格已在 `docs/specs/spike/` 冻结）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经交叉审查后合入）。
- **开源/源码可用协议**：`MIT + NO CLAUDE License (MITNC-1.0)`（`Cargo.toml` 须配置 `license-file = "LICENSE"` 且不写 `license = ...`，严禁调用 Claude 模型处理本仓内容）。

## 阶段焦点

- 依据 `docs/specs/spike/{cli-core-migration,versioned-conventions}.md` 推进零依赖 Rust `manakit` CLI 迁移、`.tmpl` 嵌入式模板改造与 `~/.agents/.coco/manakit/conventions/` 版本化规范包。

## 未决决策与已知风险

- **双宿主 `SubagentStop` 实测结论**：`AGY 1.6.1` 无 `SubagentStop` 且工作区 `PreToolUse` 崩溃时 Fail-Open；`Codex CLI 0.174.0` 的 `SubagentStop` 输出 Schema（`additionalProperties: false`）不支持替换返回父会话的消息文本。因此 Track-A 强制自动升档至 `workernel_managed`。
- **真实用户 Vault 与隐私库保护**：`/Users/masterbee/Services/Google Drive/Mirrors/hive` 仅只读参考；`local_private_vault_path` 默认 `~/Documents/CoCo/Vault` 且严格按需惰性创建，平时绝不预建。

## 验证入口

- 文档元数据、相对链接与篇幅预算检查：`managit check`（`M1` 交付后兼跑自举 `manakit check`）
- 业务构建与自动化测试：待 `M1` 建立 `Cargo.toml` 后使用 `cargo test`。

## 下一步建议阅读

- 即时接手与下一步动作：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与红测门禁：[项目路线图](roadmap.md)
- 双宿主实测矩阵：[harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)
- 需求编号与 `v2.2.1` 设计快照：[需求总览](../requirements/overview.md)
