---
summary: 记录 ManaKit 的长期定位、范围边界、核心领域术语、技术栈基线、架构模块地图与文档权属。
read_when:
  - 首次了解 ManaKit 的目标、双模 Obsidian Vault 治理边界或与 WorKernel 的分工
  - 规划 CLI、规范模板或 Codex/AGY 宿主适配层架构改动
  - 更新项目长期定位、技术栈基线或顶层目录地图
---

# 项目概述

> 本文件仅记录长期稳定的项目事实，保持精简，不记录短期进展或临时任务状态。完整立项设计快照见 [coco_workernel_design_v2.2.1.md](../requirements/sources/coco_workernel_design_v2.2.1.md)。

## 项目名片

- **项目名称**：`ManaKit`（`manage` + `kit`，演进自 `managit`，隶属 `CoCo` 体系）
- **项目类型**：`project governance CLI & harness adapter kit`
- **核心简介**：零依赖 Rust 项目治理 CLI、双模 `00~99` Obsidian Vault 初始化与校验工具、版本化通用工程规范库及 `Codex` / `Antigravity (AGY)` 运行时适配套件。

## 项目目标与价值

- **分离通用工作规范、项目代码与个人长效知识**：将通用工程方法论沉淀在 `ManaKit`，强代码耦合规格放在目标业务 Git 仓库，跨会话演进的项目知识、决策、复盘与个人全局偏好按隐私等级沉淀在结构对称的云同步 Vault 或本机非同步 Vault。
- **双模兼容 `00~99` 知识库**：既支持无 `WorKernel` 的日常纯对话 Harness 积累个人偏好与笔记，又支持 `WorKernel` 介入后的机器账本（`_workernel/`）与人类交接视图（`handoffs/CURRENT.md`）无缝衔接。
- **原生宿主零侵入挂载**：通过轻量 Hooks、MCP 配置与一键安装命令（`manakit adapter install`），让 `Codex` 与 `AGY` 原生接入 `WorKernel` 控制面并驯化原生 Subagent。

## 范围边界

- **范围内**：
  - 零依赖 Rust CLI `manakit`（承接 `managit init/finalize/check/remote`，新增 `manakit vault init/check` 与 `manakit adapter install/doctor`）。
  - 仅面向编码项目的双模对称 Vault v2 骨架模板（`Dashboard.md` Dataview 看板、根 `AGENTS.md` 与各知识索引三跳路由、`<=20` 行受控 YAML Frontmatter 规范、`PRIVACY_TIER` 与 `specs_authority` 校验）。
  - 版本化通用工程规范资产（`conventions/`，通过 `~/.agents/.coco/manakit/` 供多项目按版本引用）。
  - `Codex` 与 `Antigravity (AGY)` 宿主适配包（`PreToolUse` / `SubagentStart` / `SubagentStop` 钩子脚本、MCP Server 注册配置与精简 `SKILL.md`）。
- **范围外**：
  - 运行时守护进程、SQLite 状态机、Seatbelt 沙箱围栏、进程树 Runner 与三箱洁净室裁判引擎（归属姊妹仓库 `AMindFlow/WorKernel`）。
  - 任何重度第三方动态运行时依赖（`manakit` 核心 CLI 保持纯 Rust `std` 零外部 crate 依赖传统，或严格按已批准规格受控）。

## 领域术语

| 术语 | 定义 |
| --- | --- |
| `Dual-Mode 00~99 Vault` | 兼容纯 Harness 模式与 `WorKernel` 受控模式的 `00 - Inbox`、`10 - Global`、`20 - Projects`、`90 - Archive`、`99 - Attachments` Obsidian 知识库结构。 |
| `3-Hop Progressive Disclosure` | Agent 最多通过 `Vault AGENTS.md` -> 区域索引 -> 目标笔记 `<=20` 行 Frontmatter 三跳定位知识，禁止全库递归扫描。 |
| `specs_authority` | 编码项目的规格权威固定为 `repo`，业务 Git 仓库的 `docs/specs/` 与 `docs/project/roadmap.md` 分别是规格与路线图的单一权威来源。 |
| `PRIVACY_TIER` | 知识与证据隐私分级：`cloud-ok` 可落入云盘同步 Vault，`LOCAL_ONLY` 强制拦截并按需惰性路由至用户可配置的本机非同步库 `local_private_vault_path`（默认 `~/Documents/CoCo/Vault`，平时不预建）；其 `10 - 🧠 Global/` 与 `00 - 📪 Inbox/proposals/` 独立于云库，严禁向云同步目录写入。 |
| `Harness Taming Hooks` | 安装在 `Codex` / `AGY` 上的生命周期钩子，拦截越权文件/Shell 操作并转发 `WorKernel` 做租约与工位边界核验。 |

## 技术姿态与架构地图

- **技术栈基线**：`Rust (zero-dependency CLI) / Markdown SDD conventions / Codex & Antigravity hooks and MCP adapters`
- **计划核心目录**：
  - `src/`：`manakit` Rust CLI（`init`、`finalize`、`check`、`remote`、`vault`、`adapter` 子命令；`Cargo.toml` 使用 `license-file = "LICENSE"`）。
  - `project-template/` 与 `vault-template/`：内嵌仓库治理模板与双模 `00~99` Obsidian Vault 初始化模板。
  - `conventions/`：供项目按版本引用的通用 SDD、GitHub Flow、洁净室测试与文档治理规范。
  - `adapters/{codex,agy}/`：双宿主钩子脚本、MCP 绑定模板与接入技能。

## 文档权属

- 项目路线图（阶段进度表）：[项目路线图](roadmap.md)
- 项目动态基线：[当前状态](current-state.md)
- 需求入口与原始快照索引：[需求总览](../requirements/overview.md)
- 规格文档目录：[规格目录规则](../specs/AGENTS.md)
- 开发与交付流程：[SDD 流程](../workflow/sdd.md)、[GitHub Flow](../workflow/git.md)
- 代理治理规范：`docs/.agent/conventions/`
