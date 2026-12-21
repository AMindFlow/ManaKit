---
summary: 记录 ManaKit 当前所处里程碑（M0）、阶段焦点、已知风险与验证命令入口。
read_when:
  - 了解 ManaKit 当前所处阶段（M0）、里程碑基线或宿主适配风险
  - 查找当前仓库已确认的文档检查、Rust 构建或测试命令入口
  - 阶段或里程碑切换后同步更新项目现状基线
---

# 当前状态

> 本文件采用缓更新策略，主要在阶段/里程碑切换、验证入口变更或阶段性风险调整时更新，不重复 [项目概述](overview.md) 中的长期信息。日常在途进度请直接从 [跨会话交接文档](../.agent/handoff.md)（或特性分支 `docs/.agent/handoffs/<branch-or-workpack>.md`）切入。

## 基线状态

- **当前阶段**：`M0` — 宿主 Hook 边界实测与迁移契约冻结（立项规格 `v2.2` 已冻结入仓，准备启动 `M0` 宿主钩子实测与 `managit -> manakit` 迁移规格设计）。
- **默认分支**：`main`（遵循 GitHub Flow；特性开发在独立分支 / `git worktree` 中进行并经交叉审查后合入）。
- **开源/源码可用协议**：`MIT + NO CLAUDE License (MITNC-1.0)`（`LicenseRef-MITNC-1.0`，`Cargo.toml` 须配置 `license-file = "LICENSE"`，严禁调用 Claude 模型处理本仓内容）。

## 阶段焦点

- 实测本机 `Codex` 与 `Antigravity (AGY)` 的 Hook 拦截、参数限制与子代理回执替换能力，确定 `native_tamed` 与 `workernel_managed` 的精确触发边界。
- 只读参考 `/Users/masterbee/Codesktop/skills/managit`，在 `docs/specs/spike/` 起草 `manakit` 核心 CLI 迁移与 `manakit vault init/check` 规格。

## 未决决策与已知风险

- **宿主子代理回执净化能力差异**：若某宿主 `SubagentStop` 钩子仅能观测而无法替换返回父会话的文本，Track-A（`Tests & Oracles`）必须在适配层强制标记并自动升档至 `workernel_managed`，防止实现思路经父会话串味。
- **真实用户 Vault 保护**：本机 `/Users/masterbee/Services/Google Drive/Mirrors/hive` 仅允许只读结构对照，所有 `manakit vault init/check` 自动化测试必须在独立临时目录中执行。
- 仓库当前刚完成治理基线初始化，尚未迁入 Rust `Cargo.toml` 与 `src/` 代码。

## 验证入口

- 文档元数据、相对链接与篇幅预算检查：`managit check`（`M1` 交付后切换为自举 `manakit check`）
- 业务构建与自动化测试：待 `M1` 建立 `Cargo.toml` 后使用 `cargo test`。

## 下一步建议阅读

- 即时接手与下一步动作：[跨会话交接文档](../.agent/handoff.md)
- 阶段目标与红测门禁：[项目路线图](roadmap.md)
- 需求编号与 `v2.2` 完整设计快照：[需求总览](../requirements/overview.md)
