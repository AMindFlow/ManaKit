---
summary: 承载 ManaKit 已确认的 M0 至 M5 阶段路线图、关键交付物、红蓝对抗退出门禁与当前聚焦阶段。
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
| `M3.5` | **人类首次试用收口与四层双速知识同步**：对齐 AGY `.agents/plugins/coco-workernel/` 原生插件包与命名 Hook / 扁平 `SessionStart`/`Stop` 规范、Codex `.codex/config.toml` 自动发现、消除 `hook-guard` 误锁死 Leader 主会话与 AGY protojson 报错，并全面植入双速知识同步律与《四类即时知识同步回执》。 | AGY 4 类事件 100% 符合 protojson 契约；无子代理状态文件或匹配 Leader 会话时放行正常操作并仍守护控制面/`_workernel`/`.git`/transcript；全部中英文项目模板、Vault 模板、规范包与双宿主 `SKILL.md` 通过 0 error / 0 warning 体检。 | [adapter-installer.md](../specs/official/adapter-installer.md)、[harness-taming-hooks.md](../specs/official/harness-taming-hooks.md)、[two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md) | 已完成 |
| `M4` | **冷启动发布流与默认知识库可读（`context sync`）**：新增 GitHub Release 产物构建流，实现 `manakit context sync`（`attach` 自动触发、写入 `<commondir>/info/exclude` 零污染 `git status`）、AGY 常驻 `AGENTS.md` 插件规则与 `adapter doctor` 知识库可读性诊断。 | `cargo test` 全量通过且 `clippy -D warnings` 零告警；`attach` 后 `.coco-context/` 存在且 `git status` 洁净；`hook-guard` 阻断 Leader 误改 `.coco-context/`。 | [cli-core-migration.md](../specs/official/cli-core-migration.md)、[adapter-installer.md](../specs/official/adapter-installer.md) | 已完成 |
| `M4.5` | **Vault v2 纯编码双模对称架构升级**：锁定编码项目 `specs_authority = "repo"`，移除 Vault 内重复的 `wiki/`、`specs/`、`roadmap.md`、单文件 `pitfalls.md` 与 12 份冗余子目录 `AGENTS.md`，落地项目 Hub `README.md` + 分领域 `pitfalls/<domain>.md` + 本地私有库对称 `10 - 🧠 Global/` 与静态防回退门禁。 | 双模 Cloud/私库模板与校验器通过 `--strict`（0 errors / 0 warnings）；遗留 v1 路径硬拒止；分片避坑/ADR/全局笔记强制入链；`context sync` 对齐新结构。 | [dual-mode-vault.md](../specs/official/dual-mode-vault.md)、[two-speed-knowledge-sync.md](../specs/official/two-speed-knowledge-sync.md) | 已完成 |
| `M5` | **低风险小改快通道（Lightweight Fast-Path，规划中）**：在 `manakit` 治理模板与工作流中正式区分“日常小修小改本地快速直交”与“正式合入 `main` 完整 PR/CI/Merge Queue 门禁”，消除小改动的高流程成本；并完成新设备 Release 冷启动端到端联调。 | 待设计冻结：治理模板清晰定义快通道适用边界、升级条件与合入 `main` 门禁衔接。 | 待 `spike/` 冻结 | 规划中 |

## 当前聚焦阶段

- **当前状态**：`M0`–`M4.5`（含 Vault v2 双模对称架构升级）全部完成，进入 `M5` 演进规划阶段。
- **已闭环交付**：
  1. `manakit hook-guard --host <agy|codex>` 零依赖守卫（Leader 主会话非自锁 + 控制面/只读 `.coco-context/` 防护、受控子代理 Fail-Closed 强边界与 AGY 严格 protojson 契约）。
  2. AGY `.agents/plugins/coco-workernel/` 原生插件包、Codex `.codex/config.toml`、`manakit attach` / `context sync` / `adapter install` / `adapter doctor` 与四层双速知识同步规范模板。
- **阶段同步**：[当前状态](current-state.md)、[需求总览](../requirements/overview.md) 与 [交接文档](../.agent/handoff.md) 将在里程碑切换或跨会话交接时按双速同步律统一刷新。

## 未决规划决策

- `manakit` 已在 [cli-core-migration.md](../specs/official/cli-core-migration.md) 实现 `argv[0]` 平滑兼容 `managit` 别名调用，并已落地 `manakit hook-guard --host <agy|codex>` 与 `manakit adapter install/doctor`；依据保守正向举证原则，在尚未完成外部真宿主运行期 Fail-Closed 全量实证前，`adapter doctor` 持续如实报告 `native_tamed_admitted: false` 并强制 `Track-A` 使用 `workernel_managed`。
