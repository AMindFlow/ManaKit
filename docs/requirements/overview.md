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
| `MK-REQ-001` | 零依赖 Rust 治理 CLI 演进（从 `managit` 升级为 `manakit init/finalize/check/remote`，遵循 `MITNC-1.0` `license-file = "LICENSE"` 规范） | `M0`–`M1` | 待拆解 `spike/` | 待建 Issue | 待建 `docs/specs/spike/cli-core-migration.md` | [v2.2 立项规格](sources/coco_workernel_design_v2.2.md) |
| `MK-REQ-002` | 版本化通用工程方法论包（`~/.agents/.coco/manakit/conventions/`），解耦通用工作流规范与具体项目知识 | `M1` | 待拆解 `spike/` | 待建 Issue | 待建 `docs/specs/spike/versioned-conventions.md` | [v2.2 立项规格](sources/coco_workernel_design_v2.2.md) |
| `MK-REQ-003` | 双模兼容 `00~99` Obsidian Vault 初始化、存量非破坏升级与静态防腐化门禁（`manakit vault init/check`，支持自定义 `vault_path`、`<=20` 行 Frontmatter、三跳披露、零孤儿、`PRIVACY_TIER` 与 `specs_authority` 校验） | `M2` | 待设计 | 待建 Issue | 待建 `docs/specs/spike/dual-mode-vault.md` | [v2.2 立项规格](sources/coco_workernel_design_v2.2.md) |
| `MK-REQ-004` | `Codex` 与 `Antigravity (AGY)` 宿主生命周期钩子（`PreToolUse` / `SubagentStart` / `SubagentStop`）、Track-A 回执净化探测与控制面围栏配合 | `M0`、`M3` | 待拆解 `spike/` | 待建 Issue | 待建 `docs/specs/spike/harness-taming-hooks.md` | [v2.2 立项规格](sources/coco_workernel_design_v2.2.md) |
| `MK-REQ-005` | `manakit adapter install/doctor` 一键宿主挂载与诊断命令、MCP 绑定模板及精简宿主接入 `SKILL.md` | `M3` | 待设计 | 待建 Issue | 待建 `docs/specs/spike/adapter-installer.md` | [v2.2 立项规格](sources/coco_workernel_design_v2.2.md) |

## 原始需求快照索引（`sources/`）

`docs/requirements/sources/` 保存经用户确认并通过冷启动架构复审的不可变原始立项规格，默认不整目录读取，仅在任务命中对应章节时按需查阅。

| 文件 | 来源与日期 | 适用范围 | 备注 |
| --- | --- | --- | --- |
| [coco_workernel_design_v2.2.md](sources/coco_workernel_design_v2.2.md) | `CoCo (WorKernel + ManaKit)` 项目启动规格说明书 `v2.2`（2026-12-21，通过 `GPT-6 Astra` 冷启动终审） | 原始需求提炼、双仓架构、双模 `00~99` Obsidian Vault 详规、宿主驯化机制、旧仓提取清单与 `M0 -> M3` 路线图 | 保持原字节只读，不直接修改 |
