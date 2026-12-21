---
summary: 承载 ManaKit 已确认的 M0 至 M3 阶段路线图、关键交付物、红蓝对抗退出门禁与当前聚焦阶段。
read_when:
  - 确认 ManaKit 当前所处里程碑阶段、交付物范围或验收退出条件
  - 规划当前阶段 spike 规格拆解与跨仓（ManaKit / WorKernel）联调节点
  - 阶段切换或里程碑验收后更新路线图进度状态
---

# 项目路线图（Roadmap）

> 本路线图依据已确认并通过冷启动架构复审的立项规格 [coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md) 制定，与姊妹仓库 `AMindFlow/WorKernel` 保持 `M0 -> M3` 里程碑同步对齐。

## 愿景与最终目标

- 长期定位与范围边界以 [项目概述](overview.md) 为准。
- **核心目标**：将 `managit` 的零依赖治理能力升级为完整的 `ManaKit` 工具包，打通双模 `00~99` Obsidian Vault 自动化初始化/防腐化门禁与 `Codex` / `Antigravity (AGY)` 原生宿主适配，支撑 `CoCo` 受控并行研发体验。

## 阶段进度表

| 阶段 | 阶段目标与关键交付物 | 验收退出条件（红测门禁） | 关联需求 / 规格 | 状态 |
| --- | --- | --- | --- | --- |
| `M0` | **宿主 Hook 边界实测与迁移契约冻结**：实测当前版本 `Codex` 与 `AGY` 的 `PreToolUse` / `SubagentStart` / `SubagentStop` 拦截能力、参数改写与回执替换边界；确立从 `managit` 演进到 `manakit` CLI 的命令与模板兼容契约。 | 输出 `Codex` 与 `AGY` 宿主钩子能力实测矩阵（明确 Track-A 回执替换支持度与自动升档阈值）；冻结 `M1/M2` `spike/` 规格。 | [harness-hook-matrix.md](../specs/official/harness-hook-matrix.md) | 已完成 |
| `M1` | **`manakit` 核心 CLI 迁移与通用规范包**：基于 `managit` 零依赖 Rust 底座完成 `manakit` CLI 重命名与平滑兼容（`init` / `finalize` / `check` / `remote` / `conventions`），配置 `Cargo.toml` `license-file = "LICENSE"`，整理 `~/.agents/.coco/manakit/` 版本化规范包布局。 | `cargo test` 全量通过；`manakit check` 对新旧受管仓库与 `docs/requirements/sources/` 例外校验 0 误报；二进制保持零外部运行时依赖。 | [cli-core-migration.md](../specs/official/cli-core-migration.md)、[versioned-conventions.md](../specs/official/versioned-conventions.md) | 已完成 |
| `M2` | **双模 `00~99` Obsidian Vault 引擎（`manakit vault init/check`）**：实现自定义 `vault_path` 下的 `00~99` 目录与 `Dashboard.md` 初始化、现有 Vault 非破坏增量补齐（兼容已有 `10 - Global` 与项目笔记），以及三跳路由、`<=20` 行 Frontmatter、零孤儿文件、`PRIVACY_TIER` / `_workernel` 边界静态门禁。 | 在临时沙盒目录模拟全新 Vault 与存量 `00~99` Vault 升级均零数据覆盖；故意制造超长 Frontmatter、断链孤儿笔记、在 `_workernel/` 手写混入文件或 `LOCAL_ONLY` 越界文件均被 `manakit vault check` 精准检出。 | [dual-mode-vault.md](../specs/official/dual-mode-vault.md) | 已完成 |
| `M3` | **双宿主适配包（`Codex` + `AGY`）与跨仓联调验收**：交付 `adapters/codex` 与 `adapters/agy` 钩子脚本、MCP 挂载模板与 `manakit adapter install/doctor`，联调 `WorKernel` 完成三模式 Subagent 驯化与跨会话断点接续实战。 | 一键安装适配包后，`Codex` 与 `AGY` 在 `native_tamed` 模式下越权读写异轨工位或控制面目录 100% 被拒止；Track-A 若宿主不支持回执净化则 100% 自动路由至 `workernel_managed`。 | [harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)、[adapter-installer.md](../specs/official/adapter-installer.md) | 已完成 |

## 当前聚焦阶段

- **当前状态**：`M0`–`M3` 路线图全部里程碑已完成（零依赖 Rust CLI、版本化规范包、双模 `00~99` Obsidian Vault 引擎与 `Codex`/`AGY` 双宿主适配包全量交付）。
- **已闭环交付**：
  1. `manakit hook-guard --host <agy|codex>` 零依赖守卫（Default-Deny、禁 `fork`、控制面/`.git`/transcript 阻断、活跃房间互斥、Shell 改写与 Track-A 强制升档）。
  2. 嵌入式 `adapters/{codex,agy}/` 模板包及 `manakit attach` / `manakit adapter install` / `manakit adapter doctor`。
- **阶段同步**：[当前状态](current-state.md)、[需求总览](../requirements/overview.md) 与 [交接文档](../.agent/handoff.md) 已同步至 `M3` 结项基线。

## 未决规划决策

- `manakit` 已在 [cli-core-migration.md](../specs/official/cli-core-migration.md) 实现 `argv[0]` 平滑兼容 `managit` 别名调用，并已落地 `manakit hook-guard --host <agy|codex>` 与 `manakit adapter install/doctor`；依据保守正向举证原则，在尚未完成外部真宿主运行期 Fail-Closed 全量实证前，`adapter doctor` 持续如实报告 `native_tamed_admitted: false` 并强制 `Track-A` 使用 `workernel_managed`。
