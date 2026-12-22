---
summary: 汇总 ManaKit 完整需求登记表、里程碑归属、规格关联映射及不可变原始立项设计快照索引。
read_when:
  - 新增、梳理、拆分或追溯 ManaKit 需求与 GitHub Issue
  - 查找 MK-REQ 需求编号与里程碑阶段、维度规格或原始立项材料的对应关系
  - 检索 docs/requirements/sources/ 下的不可变立项规格快照
---

# 需求总览

> 本文件承载 `ManaKit` 完整需求登记入口与 `docs/requirements/sources/` 索引。具体实现契约与验收条件在各阶段 `docs/specs/` 维度规格中细化；阶段顺序见 [项目路线图](../project/roadmap.md)，流程见 [SDD 流程](../workflow/sdd.md)。

## 需求登记表

| 需求 / 规格编号 | 概要 | 所属阶段 | 状态 | GitHub Issue | 关联规格 | 原始快照 |
| --- | --- | --- | --- | --- | --- | --- |
| `MK-REQ-001` | 零依赖 Rust 治理 CLI 演进（从 `managit` 升级为 `manakit init/finalize/check/remote`，遵循 `MITNC-1.0` `license-file = "LICENSE"` 规范） | `M0`–`M1` | 已完成 | [#1](https://github.com/AMindFlow/ManaKit/issues/1) | [cli-core-migration.md](../specs/official/cli-core-migration.md) | [v2.2.1 立项规格](sources/coco_workernel_design_v2.2.1.md) |
| `MK-REQ-002` | 版本化通用工程方法论包（`~/.agents/.coco/manakit/conventions/`），解耦通用工作流规范与具体项目知识 | `M1` | 已完成 | [#2](https://github.com/AMindFlow/ManaKit/issues/2) | [versioned-conventions.md](../specs/official/versioned-conventions.md) | [v2.2.1 立项规格](sources/coco_workernel_design_v2.2.1.md) |
| `MK-REQ-003` | 双模兼容 `00~99` Obsidian Vault 初始化、存量非破坏升级与静态防腐化门禁（`manakit vault init/check`，支持自定义 `vault_path`、按需惰性 `local_private_vault_path`、`<=20` 行 Frontmatter、三跳披露、零孤儿、`PRIVACY_TIER` 与 `specs_authority` 校验） | `M2` | 已完成 | [#3](https://github.com/AMindFlow/ManaKit/issues/3) | [dual-mode-vault.md](../specs/official/dual-mode-vault.md) | [v2.2.1 立项规格](sources/coco_workernel_design_v2.2.1.md) |
| `MK-REQ-004` | `Codex` 与 `Antigravity (AGY)` 宿主生命周期钩子（`PreToolUse` / `SubagentStart` / `SubagentStop`）、Track-A 回执净化探测与控制面围栏配合 | `M0`、`M3` | 已完成 | [#4](https://github.com/AMindFlow/ManaKit/issues/4) | [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md) | [v2.2.1 立项规格](sources/coco_workernel_design_v2.2.1.md) |
| `MK-REQ-005` | `manakit adapter install/doctor` 一键宿主挂载与诊断命令（AGY 原生 `.agents/plugins/coco-workernel/` 插件包 + Codex `.codex/config.toml`）、MCP 绑定模板与四层双速知识同步规范模板 | `M3`、`M3.5` | 已完成 | [#5](https://github.com/AMindFlow/ManaKit/issues/5) | [adapter-installer.md](../specs/official/adapter-installer.md)、[two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md) | [v2.2.2 立项规格](sources/coco_workernel_design_v2.2.2.md) |

## 原始需求快照索引（`sources/`）

`docs/requirements/sources/` 保存经用户确认并通过冷启动架构复审的不可变原始立项规格，默认不整目录读取，仅在任务命中对应章节时按需查阅。

| 文件 | 来源与日期 | 适用范围 | 备注 |
| --- | --- | --- | --- |
| [coco_workernel_design_v2.2.2.md](sources/coco_workernel_design_v2.2.2.md) | `CoCo (WorKernel + ManaKit)` 项目启动规格说明书 `v2.2.2`（2026-12-22，当前权威快照） | 新增 §2.5 第 5 条四层双速知识同步律与《四类即时知识同步回执》，对齐 M3.5 人类首次试用收口标准 | 权威不可变快照，替代 `v2.2.1` |
| [coco_workernel_design_v2.2.1.md](sources/coco_workernel_design_v2.2.1.md) | `CoCo (WorKernel + ManaKit)` 项目启动规格说明书 `v2.2.1`（2026-12-21，历史快照） | 修订 `local_private_vault_path` 为用户可配置、默认 `~/Documents/CoCo/Vault` 且按需惰性创建 | 已被 `v2.2.2` 替代，保留历史只读 |
| [coco_workernel_design_v2.2.md](sources/coco_workernel_design_v2.2.md) | `CoCo (WorKernel + ManaKit)` 项目启动规格说明书 `v2.2`（2026-12-21，历史快照） | 原始冷启动基线 | 已被 `v2.2.1` 替代，保留历史只读 |
