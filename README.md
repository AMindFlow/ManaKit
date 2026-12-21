# ManaKit

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](LICENSE)

**ManaKit**（`manage` + `kit`，演进自 `managit`）是 **CoCo**（`Co-Code`）体系下的零依赖项目治理工具包与多宿主适配套件，与确定性运行时内核 [`AMindFlow/WorKernel`](https://github.com/AMindFlow/WorKernel) 配对使用，也可独立支持不接入 `WorKernel` 的日常纯对话 Harness。

## 核心职责

1. **零依赖项目治理 CLI（继承并升级 `managit`）**：提供仓库治理骨架初始化、受管 Markdown frontmatter / 相对链接 / 篇幅预算防漂移检查（`manakit check`）及可选远端 GitHub 规则集探测与配置（`manakit remote`）。
2. **双模兼容 `00~99` Obsidian Vault 初始化与校验（`manakit vault init/check`）**：
   - 支持用户自定义任意本地挂载云盘路径（`vault_path`，如 Google Drive / iCloud / NFS / SMB），开箱生成 `Dashboard.md`、`00 - 📪 Inbox/`、`10 - 🧠 Global/`、`20 - 🚀 Projects/`、`90 - 📦 Archive/`、`99 - 📎 Attachments/` 渐进披露知识库。
   - **双模无缝兼容**：纯 Harness 模式维护全局偏好（`10 - 🧠 Global/`）与人类交接笔记（`handoffs/CURRENT.md`）；`WorKernel` 受控模式在 `_workernel/` 写入不可变机器账本并单向覆盖派生 `handoffs/CURRENT.md`，校验三跳渐进披露、`<=20` 行 Frontmatter、零孤儿文件与 `PRIVACY_TIER` 隐私分流。
3. **版本化通用工程方法论（`conventions/`）**：分离通用工作规范（GitHub Flow、SDD、Oracle-first 验证、风险分级、文档治理）与具体项目私有知识。
4. **双宿主原生接入与子代理驯化套件（`adapters/{codex,agy}/`）**：为 `Codex` 与 `Antigravity (AGY)` 提供 `PreToolUse` / `SubagentStart` / `SubagentStop` 拦截钩子、MCP Server 注册配置及精简操作技能，使宿主在保留原生 Subagent UI 追踪体验的同时受 `WorKernel` 物理围栏保护。

## 文档导航

- 项目概述与架构边界：[docs/project/overview.md](docs/project/overview.md)
- 阶段路线图（`M0 -> M3`）：[docs/project/roadmap.md](docs/project/roadmap.md)
- 当前基线状态：[docs/project/current-state.md](docs/project/current-state.md)
- 需求登记与 `v2.2` 原始立项规格：[docs/requirements/overview.md](docs/requirements/overview.md) / [coco_workernel_design_v2.2.md](docs/requirements/sources/coco_workernel_design_v2.2.md)

## 许可证

本项目采用 [`MIT + NO CLAUDE License (MITNC-1.0)`](LICENSE)（`SPDX-License-Identifier: LicenseRef-MITNC-1.0`）。
